use super::*;
use crate::tests::{sample_attempt, sample_operation};

const OWNER: &str = "TR7NHqjeKQxGTCi8q8ZY4pL8otSzgjLj6t";
const TOKEN: &str = "TN3W4H6rK2ce4vX9YnFQHwKENnHjoxb3m9";

fn operation(attempts: Vec<TransactionAttempt>, order: Value) -> Operation {
    let mut operation = sample_operation();
    operation.attempts = attempts;
    operation.gum = Some(Funding {
        id: "order".into(),
        destination: "base".into(),
        order,
        verified: None,
        native_fee: zero(),
        spent: zero(),
        records: vec![],
    });
    operation
}

fn attempt(
    step: TransactionStep,
    status: TransactionStatus,
    seen: Option<(Execution, Finality)>,
) -> TransactionAttempt {
    let mut attempt = sample_attempt(step, status);
    attempt.tx_status = seen.map(|(execution, finality)| TxStatus::new(execution, finality));
    attempt
}

fn order(status: &str) -> Value {
    json!({"status":status,"expiresAt":now() + 60_000,
        "steps":[{"kind":"evm-approve","status":"done"},{"kind":"evm","status":"pending"}]})
}

#[test]
fn bitcoin_change_is_not_a_payout() {
    let side = |address: &str, value: u64| json!({"scriptpubkey_address":address,"value":value});
    let tx = |from: &str| json!({"vin":[{"prevout":side(from, 90)}],"vout":[side("owner", 70), side("other", 15)]});
    assert_eq!(bitcoin_credit(&tx("router"), "owner"), Ok(70));
    assert_eq!(bitcoin_credit(&tx("owner"), "owner"), Ok(0));
    assert!(bitcoin_credit(&json!({"vin":[{"prevout":null}],"vout":[]}), "owner").is_err());
}

#[test]
fn direct_native_payouts_need_the_canonical_transaction() {
    let tx = json!({"hash":"0xAB","blockHash":"0xcd","from":"0x02","to":"0xEF","value":"0x64"});
    let mut own = tx.clone();
    own["from"] = json!("0xef");
    assert_eq!(
        direct_credit(&own, "0xab", Some("0xcd"), "0xef"),
        Ok(Some(0))
    );
    let read = |hash, block, owner| direct_credit(&tx, hash, block, owner);
    assert_eq!(read("0xab", Some("0xcd"), "0xef"), Ok(Some(100)));
    assert_eq!(read("0xab", Some("0xcd"), "0x01"), Ok(None));
    assert!(read("0xac", Some("0xcd"), "0xef").is_err());
    assert!(read("0xab", Some("0xce"), "0xef").is_err());
    assert!(read("0xab", None, "0xef").is_err());
}

#[test]
fn only_an_open_order_with_unsigned_steps_can_continue() {
    let approval = attempt(
        TransactionStep::Approval,
        TransactionStatus::Confirmed,
        Some((Execution::Succeeded, Finality::Finalized)),
    );
    let mut saved = operation(vec![approval], order("awaiting_signature"));
    assert!(resumable(&saved, &order("awaiting_signature")));
    assert!(!resumable(&saved, &order("delivered")));
    let mut expired = order("awaiting_signature");
    expired["expiresAt"] = json!(now());
    assert!(!resumable(&saved, &expired));
    // A broadcast step is followed on chain, never signed again.
    let records = &mut saved.gum.as_mut().unwrap().records;
    records.push(Record {
        n: 2,
        tx_hash: "0xab".into(),
        body: json!({"txHash":"0xab"}),
        reported: false,
    });
    assert!(!resumable(&saved, &order("executing")));
    // A saved signature can be handed to GUM again.
    saved.gum.as_mut().unwrap().records[0].body = json!({"signature":"ab"});
    assert!(resumable(&saved, &order("executing")));
}

#[test]
fn orders_close_as_unsent_only_when_nothing_can_land() {
    let send = TransactionStep::Send;
    let failed = (Execution::Failed, Finality::Finalized);
    let passed = (Execution::Succeeded, Finality::Finalized);
    let approval = attempt(
        TransactionStep::Approval,
        TransactionStatus::Confirmed,
        Some(passed.clone()),
    );
    for (status, seen, expected) in [
        (TransactionStatus::Failed, Some(failed), true),
        (TransactionStatus::Failed, None, true),
        (
            TransactionStatus::Failed,
            Some((Execution::Failed, Finality::Included)),
            false,
        ),
        (TransactionStatus::SubmissionUnknown, None, false),
        (TransactionStatus::Confirmed, Some(passed), false),
    ] {
        let attempts = vec![approval.clone(), attempt(send, status, seen)];
        assert_eq!(
            unfunded(&operation(attempts, json!({}))),
            expected,
            "{status:?}"
        );
    }
    let mut closed = crate::operations::create_send_operation(
        crate::dto::AssetIdentity::new("ethereum", None),
        "sender".into(),
        "recipient".into(),
        1,
        "ETH".into(),
        "GUM order".into(),
    );
    closed.attempts = vec![approval];
    closed.gum = operation(vec![], json!({})).gum;
    assert!(unfunded(&closed));
    let label = |operation: &Operation| {
        crate::operations::operation_activity(operation)
            .unwrap()
            .status
    };
    assert_eq!(label(&closed), "pending");
    closed.gum.as_mut().unwrap().verified = Some(json!({"status":"expired"}));
    assert_eq!(label(&closed), "failed");
}

#[test]
fn payouts_belong_to_one_order_and_are_not_older() {
    let minute = 60_000;
    let ordered = 1_000 * minute;
    assert!(check_age("base", Some(ordered - 9 * minute), ordered).is_ok());
    assert!(check_age("base", Some(ordered - 11 * minute), ordered).is_err());
    // Bitcoin block times may lag far behind the real time.
    assert!(check_age("bitcoin", Some(ordered - 90 * minute), ordered).is_ok());
    assert!(check_age("bitcoin", Some(ordered - 121 * minute), ordered).is_err());
    assert!(check_age("solana", None, ordered).is_err());

    let mut earlier = operation(vec![], order("delivered"));
    let gum = earlier.gum.as_mut().unwrap();
    gum.id = "earlier".into();
    gum.verified = Some(json!({"destinationTx":"0xAB","refundTx":null}));
    let operations = [earlier, operation(vec![], order("executing"))];
    assert!(claimed(&operations, "order", "evm:8453", "0xab"));
    assert!(!claimed(&operations, "order", "solana:mainnet", "0xab"));
    assert!(!claimed(&operations, "order", "evm:8453", "0xcd"));
    assert!(!claimed(&operations, "earlier", "evm:8453", "0xab"));
}

#[test]
fn solana_credits_use_finalized_balance_changes() {
    let proof = json!({"slot":9,"transaction":{"signatures":["sig"],"message":{"accountKeys":[
        {"pubkey":"payer"},{"pubkey":"owner"}]}},"meta":{"err":null,
        "preBalances":[10,100],"postBalances":[5,160],
        "preTokenBalances":[],
        "postTokenBalances":[{"accountIndex":1,"mint":"mint","owner":"owner","uiTokenAmount":{"amount":"40"}}]}});
    assert_eq!(
        solana_credit(&proof, "sig", Some(9), "owner", "native"),
        Ok(60)
    );
    assert_eq!(
        solana_credit(&proof, "sig", Some(9), "owner", "mint"),
        Ok(40)
    );
    assert_eq!(
        solana_credit(&proof, "sig", Some(9), "payer", "mint"),
        Ok(0)
    );
    assert!(solana_credit(&proof, "other", Some(9), "owner", "native").is_err());
    assert!(solana_credit(&proof, "sig", Some(8), "owner", "native").is_err());
}

#[test]
fn traced_payouts_count_only_coin_that_moved() {
    let (owner, router) = ("0xAA", "0xbb");
    let call = |kind: &str, from: &str, to: &str, value: &str| json!({"type":kind,"from":from,"to":to,"value":value,"input":"0x"});
    let tx = json!({"from":"0xcc","to":router,"input":"0x1234","value":"0x0"});
    let mut trace = json!({"type":"CALL","from":"0xCC","to":"0xBB","input":"0x1234","value":"0x0"});
    let mut reverted = call("CALL", router, owner, "0x64");
    reverted["error"] = json!("execution reverted");
    let mut outer = call("CALL", router, "0xdd", "0x0");
    outer["error"] = json!("out of gas");
    outer["calls"] = json!([call("CALL", "0xdd", owner, "0x64")]);
    let mut view = json!({"type":"STATICCALL","from":router,"to":"0xdd"});
    view["calls"] = json!([call("DELEGATECALL", router, owner, "0x64")]);
    let mut inner = call("DELEGATECALL", router, "0xdd", "0x0");
    inner["calls"] = json!([call("CALL", router, "0xaa", "0x28")]);
    trace["calls"] = json!([
        inner,
        reverted,
        outer,
        view,
        call("SELFDESTRUCT", "0xdd", owner, "0x5"),
        call("CALL", owner, router, "0x3")
    ]);
    assert_eq!(traced_credit(&trace, &tx, owner), Ok(42));
    assert_eq!(traced_credit(&trace, &tx, "0xee"), Ok(0));
    for (field, value) in [
        ("from", json!("0xdd")),
        ("to", json!("0xdd")),
        ("input", json!("0x")),
        ("value", json!("0x1")),
        ("error", json!("reverted")),
        ("type", json!("NEW")),
    ] {
        let mut other = trace.clone();
        other[field] = value;
        assert!(traced_credit(&other, &tx, owner).is_err(), "{field}");
    }
}

#[test]
fn traced_payouts_must_fit_the_balance_change() {
    let same = (Some(4), Some(4));
    assert!(check_balance(10, same, (Some(5), Some(15))).is_ok());
    assert!(check_balance(10, same, (Some(5), Some(14))).is_err());
    // Spending in the same block, or a pruned balance, leaves nothing to compare.
    assert!(check_balance(10, (Some(4), Some(5)), (Some(5), Some(2))).is_ok());
    assert!(check_balance(10, same, (None, Some(2))).is_ok());
}

#[test]
fn tron_credits_cover_tokens_and_contract_payouts() {
    let address = |a: &str| providers::tron::tron_address_to_hex(a).unwrap();
    let owner = address(OWNER);
    let word = |a: &str| format!("{:0>64}", &address(a)[2..]);
    let log = |from: &str, to: &str, amount: u64| {
        json!({"address":&address(TOKEN)[2..],"topics":[TRANSFER, word(from), word(to)],
            "data":format!("{amount:064x}")})
    };
    let tx = json!({"txID":"id","raw_data":{"contract":[{"type":"TriggerSmartContract"}]}});
    let info = json!({"id":"id","log":[log(TOKEN, OWNER, 70), log(OWNER, TOKEN, 20)],
        "internal_transactions":[
            {"transferTo_address":owner,"callValueInfo":[{"callValue":30},{"callValue":5,"tokenId":"1"}]},
            {"transferTo_address":owner,"rejected":true,"callValueInfo":[{"callValue":99}]}]});
    assert_eq!(tron_credit(&tx, &info, "id", OWNER, TOKEN), Ok(50));
    assert_eq!(tron_credit(&tx, &info, "id", OWNER, "native"), Ok(30));
    assert!(tron_credit(&tx, &info, "other", OWNER, "native").is_err());
    // TRX the owner put in is not income when it comes back.
    let paid = |kind: &str, value: Value| json!({"txID":"id","raw_data":{"contract":[{"type":kind,"parameter":{"value":value}}]}});
    let call = paid(
        "TriggerSmartContract",
        json!({"owner_address":owner,"call_value":12}),
    );
    assert_eq!(tron_credit(&call, &info, "id", OWNER, "native"), Ok(18));
    let own = paid(
        "TransferContract",
        json!({"owner_address":owner,"to_address":owner,"amount":9}),
    );
    assert_eq!(
        tron_credit(&own, &json!({"id":"id"}), "id", OWNER, "native"),
        Ok(0)
    );
}
