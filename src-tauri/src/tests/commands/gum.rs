use super::*;

const SENDER: &str = "0x1111111111111111111111111111111111111111";
const DEPOSIT: &str = "0x2222222222222222222222222222222222222222";

fn reviewed() -> (Offer, Value) {
    let quote = json!({"id":"q","route":{"name":"Relay"},
        "from":{"chain":"evm:1","token":"native","decimals":18},
        "to":{"chain":"solana:mainnet","token":"native","decimals":9},
        "amountIn":"100","minAmountOut":"20"});
    let offer = Offer {
        generation: 0,
        network: "ethereum".into(),
        destination: "solana".into(),
        symbol: "ETH".into(),
        token: None,
        sender: SENDER.into(),
        recipient: "SolAddress".into(),
        quote: quote.clone(),
    };
    let expires = now() + 60_000;
    let mut order = quote;
    order["id"] = json!("order-1");
    order["quoteId"] = json!("q");
    order["status"] = json!("awaiting_signature");
    order["sender"] = json!(SENDER);
    order["recipient"] = json!("SolAddress");
    order["expiresAt"] = json!(expires);
    order["deposit"] = json!({"address":DEPOSIT});
    order["steps"] = json!([{"kind":"manual","status":"pending","to":DEPOSIT,"amount":"100",
        "refundTo":SENDER,"deadline":expires}]);
    (offer, order)
}

#[test]
fn orders_stay_bound_to_the_reviewed_quote_and_wallet() {
    let (offer, order) = reviewed();
    validate_order(&offer, &order).unwrap();
    for (pointer, value) in [
        ("/id", json!("../orders")),
        ("/recipient", json!("solAddress")),
        ("/sender", json!(DEPOSIT)),
        ("/minAmountOut", json!("19")),
        ("/amountIn", json!("101")),
        ("/from/token", json!("other")),
        ("/expiresAt", json!(0)),
        ("/steps/0/deadline", json!(0)),
        ("/steps/0/status", json!("done")),
        ("/status", json!("executing")),
    ] {
        let mut changed = order.clone();
        *changed.pointer_mut(pointer).unwrap() = value;
        assert!(validate_order(&offer, &changed).is_err(), "{pointer}");
    }
}

#[test]
fn router_fee_counts_only_in_the_source_coin() {
    let (mut offer, _) = reviewed();
    offer.token = Some(DEPOSIT.into());
    offer.quote["additionalSourceFee"] = json!({"amount":"7","symbol":"ETH","decimals":18});
    assert_eq!(quoted_native_fee(&offer), 7);
    offer.quote["additionalSourceFee"]["symbol"] = json!("USDC");
    assert_eq!(quoted_native_fee(&offer), 0);
    offer.quote["additionalSourceFee"]["symbol"] = json!("ETH");
    offer.token = None;
    assert_eq!(quoted_native_fee(&offer), 0);
}

#[test]
fn saved_deposits_from_before_step_records_still_load() {
    let funding: Funding = serde_json::from_value(json!({
        "id":"order-1","destination":"solana","order":{"id":"order-1"},"verified":null
    }))
    .unwrap();
    assert_eq!(
        (funding.native_fee.as_str(), funding.spent.as_str()),
        ("0", "0")
    );
    assert!(funding.records.is_empty());
}
