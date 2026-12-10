use super::{parse_tron_simulated_transfer_tax, parse_tron_tx_observation};
use crate::tx::tx_status::{Execution, Finality, legacy_tx_status};
use serde_json::json;

#[test]
fn finalizes_tron_only_with_matching_solidified_execution() {
    let id = "ab".repeat(32);
    let json = json!({"id":id,"blockNumber":42,"blockTimeStamp":123,"receipt":{}});
    let observation = parse_tron_tx_observation(&json).unwrap().unwrap();
    assert_eq!(observation.execution, Execution::Succeeded);
    assert_eq!(
        super::finalize_tron_observation(observation.clone(), &json, &id)
            .unwrap()
            .unwrap()
            .finality,
        Finality::Finalized
    );
    assert_eq!(
        super::finalize_tron_observation(observation.clone(), &json!({}), &id)
            .unwrap()
            .unwrap()
            .finality,
        Finality::Included
    );
    assert!(
        super::finalize_tron_observation(
            observation.clone(),
            &json!({"id":"cd".repeat(32),"blockNumber":42,"result":"SUCESS"}),
            &id
        )
        .is_err()
    );
    assert!(
        super::finalize_tron_observation(
            observation.clone(),
            &json!({"id":id,"result":"SUCESS"}),
            &id
        )
        .is_err()
    );
    for changed in [
        json!({"id":id,"blockNumber":43,"result":"SUCESS"}),
        json!({"id":id,"blockNumber":42,"result":"FAILED"}),
    ] {
        let final_observation =
            super::finalize_tron_observation(observation.clone(), &changed, &id)
                .unwrap()
                .unwrap();
        assert_eq!(final_observation.finality, Finality::Finalized);
        assert_eq!(
            final_observation.block_height,
            changed["blockNumber"].as_u64()
        );
        assert_eq!(
            final_observation.execution,
            if changed["result"] == "FAILED" {
                Execution::Failed
            } else {
                Execution::Succeeded
            }
        );
    }
}

#[test]
fn parses_tron_execution_without_assuming_solidification() {
    for (result, execution) in [
        ("SUCCESS", Execution::Succeeded),
        ("REVERT", Execution::Failed),
        ("OUT_OF_ENERGY", Execution::Failed),
    ] {
        let observation =
            parse_tron_tx_observation(&json!({"receipt":{"result":result},"blockNumber":42}))
                .unwrap()
                .unwrap();
        assert_eq!(observation.execution, execution);
        assert_eq!(observation.finality, Finality::Included);
        assert_eq!(observation.block_height, Some(42));
        assert_eq!(observation.block_hash, None);
        assert_eq!(observation.confirmations, None);
        assert_eq!(
            legacy_tx_status(Some(observation)).as_deref(),
            Some(if result == "SUCCESS" {
                "confirmed"
            } else {
                "failed"
            })
        );
    }
}

#[test]
fn parses_tron_explicit_native_transaction_results_without_a_contract_receipt() {
    for (result, execution) in [
        ("SUCESS", Execution::Succeeded),
        ("FAILED", Execution::Failed),
    ] {
        let observation = parse_tron_tx_observation(&json!({"result":result,"blockNumber":42}))
            .unwrap()
            .unwrap();
        assert_eq!(observation.execution, execution);
        assert_eq!(observation.finality, Finality::Included);
    }
    let failed = parse_tron_tx_observation(
        &json!({"result":"FAILED","receipt":{"result":"DEFAULT"},"blockNumber":42}),
    )
    .unwrap()
    .unwrap();
    assert_eq!(failed.execution, Execution::Failed);
}

#[test]
fn parses_tron_simulated_transfer_tax_from_transfer_logs() {
    let token = "aa".repeat(20);
    let owner = "bb".repeat(20);
    let probe = "11".repeat(20);
    let word = |account: &str| format!("{:0>64}", account);
    let response = json!({
        "result": {"result": true},
        "transaction": {"ret": [{}]},
        "logs": [{
            "address": format!("41{token}"),
            "topics": [
                "ddf252ad1be2c89b69c2b068fc378daa952ba7f163c4a11628f55a4df523b3ef",
                word(&owner),
                word(&probe),
            ],
            "data": format!("{:064x}", 990_000_u128),
        }],
    });
    let tax = parse_tron_simulated_transfer_tax(
        &response,
        &format!("41{token}"),
        &format!("41{owner}"),
        1_000_000,
    )
    .unwrap()
    .unwrap();
    assert_eq!(tax.basis_points, 100);
    assert_eq!(tax.maximum_fee, None);

    let mut failed = response.clone();
    failed["transaction"]["ret"][0]["ret"] = json!("FAILED");
    assert!(
        parse_tron_simulated_transfer_tax(&failed, &token, &owner, 1_000_000)
            .unwrap()
            .is_none()
    );
}

#[test]
fn portfolio_retains_failed_tokens_and_probes_only_positive_balances() {
    use crate::providers::cctp::tests::MockRpc;
    use serde_json::json;

    let config = super::tron_config().unwrap();
    let owner = config.tokens[0].token_address.as_deref().unwrap();
    let held = super::tron_address_to_hex(owner).unwrap();
    let failed = config.tokens[1].token_address.clone().unwrap();
    let failed_hex = super::tron_address_to_hex(&failed).unwrap();
    let server = MockRpc::new(move |request| match request["function_selector"].as_str() {
        None => json!({"balance": 5}),
        Some("balanceOf(address)") if request["contract_address"] == failed_hex => {
            json!({"result":{"result":false}})
        }
        Some("balanceOf(address)") => {
            let balance = u64::from(request["contract_address"] == held);
            json!({"result":{"result":true},"constant_result":[format!("{balance:064x}")]})
        }
        Some("transfer(address,uint256)") => {
            assert_eq!(request["contract_address"], held);
            json!({"result":{"result":false}})
        }
        _ => panic!("unexpected Tron request"),
    });
    let cached = crate::dto::Asset {
        solana_token: None,
        transfer_tax: None,
        symbol: "cached".into(),
        unicode_symbol: None,
        name: "Cached token".into(),
        balance: "123".into(),
        decimals: 6,
        price_usd: 0.0,
        change_24h: 0.0,
        network: config.id.clone(),
        token_address: Some(failed),
    };
    let refresh = super::super::http::tests::runtime().block_on(super::fetch_tron_assets_at(
        &reqwest::Client::new(),
        config,
        &server.url,
        owner,
        &[cached],
    ));
    assert!(refresh.balance_failed);
    assert_eq!(refresh.assets.len(), config.tokens.len() + 1);
    assert_eq!(refresh.assets[1].balance, "1");
    assert_eq!(refresh.assets[2].balance, "123");
    for (asset, token) in refresh.assets[1..].iter().zip(&config.tokens) {
        assert_eq!(asset.token_address, token.token_address);
    }
    assert_eq!(
        server.requests.lock().unwrap().len(),
        config.tokens.len() + 2
    );
}

#[test]
fn rejects_malformed_tron_status_and_metadata() {
    for value in [
        json!(null),
        json!({"Error":"lookup failed"}),
        json!({"receipt":{"result":123}}),
        json!({"receipt":{"result":"invalid"}}),
        json!({"receipt":{"result":"SUCCESS"},"blockNumber":-1}),
    ] {
        assert!(parse_tron_tx_observation(&value).is_err());
    }
}

#[test]
fn returns_no_tron_observation_without_execution_evidence() {
    for value in [
        json!({}),
        json!({"receipt":{}}),
        json!({"receipt":{"result":"DEFAULT"}}),
    ] {
        assert!(parse_tron_tx_observation(&value).unwrap().is_none());
    }
}
