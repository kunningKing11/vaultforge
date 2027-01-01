use super::*;

const SENDER: &str = "0x1111111111111111111111111111111111111111";
const ROUTER: &str = "0x2222222222222222222222222222222222222222";
const TOKEN: &str = "0x3333333333333333333333333333333333333333";
const SOL_SENDER: &str = "HAgk14JpMQLgt6rVgv7cBQFJWFto5Dqxi472uT3DKpqk";
const SOL_DEPOSIT: &str = "9xQeWvG816bUx9EPjHmaT23yvVM2ZWbrrpZb9PusVFin";
const USDC_MINT: &str = "EPjFWdd5AufqSSqeM2qN1xzybapC8G4wEGGkZwyTDt1v";
const TRON_SENDER: &str = "TR7NHqjeKQxGTCi8q8ZY4pL8otSzgjLj6t";
const TRON_ROUTER: &str = "TN3W4H6rK2ce4vX9YnFQHwKENnHjoxb3m9";

fn transfer(network: &str, sender: &str, token: Option<&str>) -> Transfer {
    Transfer {
        network: network.into(),
        sender: sender.into(),
        token: token.map(Into::into),
        decimals: 6,
        amount: 100,
        native_fee: 0,
        output: None,
        held: vec![],
    }
}

fn approve(spender: &str, amount: u128) -> String {
    format!(
        "0x095ea7b3{:0>64}{amount:064x}",
        spender.trim_start_matches("0x")
    )
}

fn token_order() -> Value {
    json!({"steps":[
        {"n":1,"kind":"evm-approve","status":"pending","chainId":1,"token":TOKEN,
            "spender":ROUTER,"amount":"100","data":approve(ROUTER, 100)},
        {"n":2,"kind":"evm","status":"pending","chainId":1,"to":ROUTER,"data":"0xdeadbeef",
            "value":"0","funding":true,"waitForReceipt":false}
    ]})
}

fn rejects(transfer: &Transfer, order: &Value, changes: &[(&str, Value)]) {
    check(transfer, order).unwrap();
    for (pointer, value) in changes {
        let mut changed = order.clone();
        *changed.pointer_mut(pointer).unwrap() = value.clone();
        assert!(check(transfer, &changed).is_err(), "{pointer} = {value}");
    }
}

fn tron_transaction(call: &EvmCall, fee: u64, memo: Option<&str>) -> Value {
    // Ask the checker for its own encoding by correcting one field at a time.
    let owner = crate::providers::tron::tron_address_to_hex(TRON_SENDER).unwrap();
    let to = crate::providers::tron::tron_address_to_hex(&call.to).unwrap();
    let native = call.data.is_empty();
    let name = if native {
        "TransferContract"
    } else {
        "TriggerSmartContract"
    };
    let url = format!("type.googleapis.com/protocol.{name}");
    let value = if native {
        json!({"amount":call.value as u64,"owner_address":owner,"to_address":to})
    } else {
        json!({"data":hex::encode(&call.data),"owner_address":owner,"contract_address":to})
    };
    let mut raw = json!({"contract":[{"parameter":{"value":value,"type_url":url},"type":name}],
        "ref_block_bytes":"a1b2","ref_block_hash":"0102030405060708",
        "expiration":1_700_000_060_000u64,"timestamp":1_700_000_000_000u64});
    if fee > 0 {
        raw["fee_limit"] = json!(fee);
    }
    if let Some(memo) = memo {
        raw["data"] = json!(memo);
    }
    let field = |n: u64, bytes: &[u8]| {
        let mut out = vec![];
        bytes_field(n, bytes, &mut out);
        out
    };
    let mut body = [
        field(1, &hex::decode(&owner).unwrap()),
        field(2, &hex::decode(&to).unwrap()),
    ]
    .concat();
    int_field(3, call.value as u64, &mut body);
    body.extend(field(4, &call.data));
    let mut contract = vec![];
    int_field(1, if native { 1 } else { 31 }, &mut contract);
    contract.extend(field(
        2,
        &[field(1, url.as_bytes()), field(2, &body)].concat(),
    ));
    let mut bytes = [field(1, &[0xa1, 0xb2]), field(4, &[1, 2, 3, 4, 5, 6, 7, 8])].concat();
    int_field(8, 1_700_000_060_000, &mut bytes);
    bytes.extend(field(10, &hex::decode(memo.unwrap_or_default()).unwrap()));
    bytes.extend(field(11, &contract));
    int_field(14, 1_700_000_000_000, &mut bytes);
    int_field(18, fee, &mut bytes);
    json!({"visible":false,"txID":hex::encode(Sha256::digest(&bytes)),
        "raw_data":raw,"raw_data_hex":hex::encode(bytes)})
}

fn solana_order(instructions: &[Instruction], deposit: Option<&str>) -> Value {
    let sender = solana_key(SOL_SENDER).unwrap();
    let message =
        solana_message::v0::Message::try_compile(&sender, instructions, &[], Default::default())
            .unwrap();
    let signers = usize::from(message.header.num_required_signatures);
    let transaction = VersionedTransaction {
        signatures: vec![Default::default(); signers],
        message: VersionedMessage::V0(message),
    };
    let raw = STANDARD.encode(wincode::serialize(&transaction).unwrap());
    let mut order = json!({"steps":[{"n":1,"kind":"svm","status":"pending","submit":"broadcast","transaction":raw}]});
    if let Some(deposit) = deposit {
        order["deposit"] = json!({"address":deposit});
    }
    order
}

#[test]
fn bitcoin_psbt_must_pay_only_the_deposit_and_change() {
    use bitcoin::{Amount, OutPoint, Sequence, Transaction, TxIn, TxOut, hashes::Hash};
    let sender = "bc1qar0srrr7xfkvy5l643lydnw9re59gtzzwf5mdq";
    let deposit = "bc1p5cyxnuxmeuwuvkwfem96lqzszd02n6xdcjrs20cac6yqjjwudpxqkedrcr";
    let script = |address: &str| {
        crate::address::bitcoin::parse_address(address)
            .unwrap()
            .script_pubkey()
    };
    let build = |to: &str, change_to: &str, sequence: Sequence, claimed: u64| {
        let mut psbt = Psbt::from_unsigned_tx(Transaction {
            version: bitcoin::transaction::Version::TWO,
            lock_time: bitcoin::absolute::LockTime::ZERO,
            input: vec![TxIn {
                previous_output: OutPoint::new(bitcoin::Txid::all_zeros(), 1),
                sequence,
                ..Default::default()
            }],
            output: vec![
                TxOut {
                    value: Amount::from_sat(10_000),
                    script_pubkey: script(to),
                },
                TxOut {
                    value: Amount::from_sat(5_000),
                    script_pubkey: script(change_to),
                },
            ],
        })
        .unwrap();
        psbt.inputs[0].witness_utxo = Some(TxOut {
            value: Amount::from_sat(claimed),
            script_pubkey: script(sender),
        });
        STANDARD.encode(psbt.serialize())
    };
    let mut transfer = transfer("bitcoin", sender, None);
    transfer.amount = 10_000;
    let final_sequence = Sequence::ENABLE_RBF_NO_LOCKTIME;
    let order = json!({"deposit":{"address":deposit},"steps":[{"n":1,"kind":"bitcoin","status":"pending",
        "psbt":build(deposit, sender, final_sequence, 15_500),"to":deposit,"amount":"10000","fee":"500","funding":true}]});
    let other = "bc1qw508d6qejxtdg4y5r3zarvary0c5xw7kv8f3t4";
    rejects(
        &transfer,
        &order,
        &[
            ("/steps/0/fee", json!("501")),
            ("/steps/0/amount", json!("9999")),
            ("/steps/0/to", json!(other)),
            (
                "/steps/0/psbt",
                json!(build(other, sender, final_sequence, 15_500)),
            ),
            (
                "/steps/0/psbt",
                json!(build(deposit, other, final_sequence, 15_500)),
            ),
            (
                "/steps/0/psbt",
                json!(build(deposit, sender, Sequence::from_height(5), 15_500)),
            ),
            (
                "/steps/0/psbt",
                json!(build(deposit, sender, final_sequence, 900_000)),
            ),
            ("/steps/0/psbt", json!("bm90IGEgcHNidA==")),
        ],
    );
}

#[test]
fn evm_approvals_match_the_reviewed_token_and_amount() {
    let transfer = transfer("ethereum", SENDER, Some(TOKEN));
    let order = token_order();
    let steps = check(&transfer, &order).unwrap();
    assert!(!steps[0].funding && steps[1].funding && !steps[0].exact);
    rejects(
        &transfer,
        &order,
        &[
            ("/steps/0/token", json!(ROUTER)),
            ("/steps/0/spender", json!(SENDER)),
            ("/steps/0/amount", json!("101")),
            ("/steps/0/data", json!(approve(ROUTER, 101))),
            ("/steps/0/data", json!(approve(TOKEN, 100))),
            ("/steps/0/chainId", json!(10)),
            ("/steps/0/n", json!(2)),
            ("/steps/1/funding", json!(false)),
        ],
    );
}

#[test]
fn evm_deposits_are_exactly_the_reviewed_transfer() {
    let transfer = transfer("ethereum", SENDER, None);
    let order = json!({"deposit":{"address":ROUTER},"steps":[{"n":1,"kind":"evm","status":"pending",
        "chainId":1,"to":ROUTER,"value":"0x64","data":"0x","funding":true}]});
    assert!(check(&transfer, &order).unwrap()[0].exact);
    rejects(
        &transfer,
        &order,
        &[
            ("/steps/0/to", json!(TOKEN)),
            ("/steps/0/value", json!("99")),
            ("/steps/0/data", json!("0xdeadbeef")),
            ("/deposit/address", json!(TOKEN)),
        ],
    );
}

#[test]
fn evm_router_calls_cannot_touch_tokens_or_overspend() {
    let held = "0x4444444444444444444444444444444444444444";
    let mut transfer = transfer("ethereum", SENDER, Some(TOKEN));
    transfer.held = vec![held.into()];
    let order = token_order();
    rejects(
        &transfer,
        &order,
        &[
            ("/steps/1/to", json!(TOKEN)),
            ("/steps/1/to", json!(held)),
            ("/steps/1/to", json!(SENDER)),
            ("/steps/1/data", json!("0xa9059cbb")),
            ("/steps/1/data", json!("0xd505accf00")),
            ("/steps/1/value", json!("1")),
            ("/steps/1/kind", json!("svm")),
        ],
    );
    let mut with_fee = order;
    with_fee["steps"][1]["value"] = json!("7");
    transfer.native_fee = 7;
    check(&transfer, &with_fee).unwrap();
    transfer.native_fee = 6;
    assert!(check(&transfer, &with_fee).is_err());
}

#[test]
fn manual_deposits_refund_to_the_wallet() {
    let transfer = transfer("ethereum", SENDER, None);
    let order = json!({"deposit":{"address":ROUTER},"steps":[{"kind":"manual","status":"pending",
        "to":ROUTER,"amount":"100","refundTo":SENDER}]});
    rejects(
        &transfer,
        &order,
        &[
            ("/steps/0/to", json!(SENDER)),
            ("/steps/0/refundTo", json!(ROUTER)),
            ("/steps/0/amount", json!("101")),
        ],
    );
}

#[test]
fn solana_deposits_match_a_locally_built_transfer() {
    let token = transfer("solana", SOL_SENDER, Some(USDC_MINT));
    let native = transfer("solana", SOL_SENDER, None);
    for transfer in [&token, &native] {
        let good = deposit_instructions(transfer, SOL_DEPOSIT, TOKEN_PROGRAMS[0]).unwrap();
        let steps = check(transfer, &solana_order(&good, Some(SOL_DEPOSIT))).unwrap();
        assert!(steps[0].exact && steps[0].funding);
        let mut larger = (*transfer).clone();
        larger.amount += 1;
        let bad = deposit_instructions(&larger, SOL_DEPOSIT, TOKEN_PROGRAMS[0]).unwrap();
        assert!(check(transfer, &solana_order(&bad, Some(SOL_DEPOSIT))).is_err());
        let elsewhere = deposit_instructions(transfer, USDC_MINT, TOKEN_PROGRAMS[0]).unwrap();
        assert!(check(transfer, &solana_order(&elsewhere, Some(SOL_DEPOSIT))).is_err());
    }
}

#[test]
fn solana_routes_cannot_take_account_control() {
    let transfer = transfer("solana", SOL_SENDER, Some(USDC_MINT));
    let sender = solana_key(SOL_SENDER).unwrap();
    let other = solana_key(SOL_DEPOSIT).unwrap();
    let instruction = |program: &str, data: Vec<u8>| Instruction {
        program_id: solana_key(program).unwrap(),
        accounts: vec![
            AccountMeta::new(other, false),
            AccountMeta::new(other, false),
            AccountMeta::new(sender, true),
        ],
        data,
    };
    let token = TOKEN_PROGRAMS[0];
    let approve = |amount: u64| [vec![4], amount.to_le_bytes().to_vec()].concat();
    check(
        &transfer,
        &solana_order(&[instruction(USDC_MINT, vec![1, 2, 3])], None),
    )
    .unwrap();
    check(
        &transfer,
        &solana_order(&[instruction(token, approve(100))], None),
    )
    .unwrap();
    for (program, data) in [
        (SYSTEM, vec![1, 0, 0, 0]),
        (SYSTEM, vec![4, 0, 0, 0]),
        (token, vec![6]),
        (token, vec![8]),
        (token, vec![9]),
        (token, approve(101)),
    ] {
        let order = solana_order(&[instruction(program, data.clone())], None);
        assert!(check(&transfer, &order).is_err(), "{program} {data:?}");
    }
    let mut foreign = transfer.clone();
    foreign.sender = SOL_DEPOSIT.into();
    assert!(
        check(
            &foreign,
            &solana_order(&[instruction(USDC_MINT, vec![1])], None)
        )
        .is_err()
    );
}

#[test]
fn tron_memos_only_accompany_a_plain_transfer() {
    let transfer = transfer("tron", TRON_SENDER, None);
    let call = EvmCall {
        to: TRON_ROUTER.into(),
        value: 100,
        data: vec![],
    };
    let order = json!({"steps":[{"n":1,"kind":"tron","status":"pending","to":TRON_ROUTER,"data":"0x",
        "value":"100","memo":"abcd","funding":true,"transaction":tron_transaction(&call, 0, Some("abcd"))}]});
    rejects(
        &transfer,
        &order,
        &[
            ("/steps/0/memo", json!("abce")),
            ("/steps/0/value", json!("99")),
        ],
    );
}

#[test]
fn tron_transactions_are_rebuilt_from_the_checked_call() {
    let transfer = transfer("tron", TRON_SENDER, None);
    let call = EvmCall {
        to: TRON_ROUTER.into(),
        value: 0,
        data: vec![0xde, 0xad, 0xbe, 0xef],
    };
    let mut order = json!({"steps":[{"n":1,"kind":"tron","status":"pending","to":TRON_ROUTER,
        "data":"0xdeadbeef","value":"0","funding":true,
        "transaction":tron_transaction(&call, 30_000_000, None)}]});
    rejects(
        &transfer,
        &order,
        &[
            ("/steps/0/data", json!("0xdeadbeee")),
            ("/steps/0/to", json!(TRON_SENDER)),
            ("/steps/0/transaction/visible", json!(true)),
            ("/steps/0/transaction/txID", json!("00")),
            ("/steps/0/transaction/raw_data_hex", json!("0a02a1b2")),
            ("/steps/0/transaction/raw_data/fee_limit", json!(31_000_000)),
            (
                "/steps/0/transaction/raw_data/expiration",
                json!(1_800_000_000_000u64),
            ),
        ],
    );
    let expensive = tron_transaction(&call, MAX_TRON_FEE + 1, None);
    order["steps"][0]["transaction"] = expensive;
    assert!(check(&transfer, &order).is_err());
    order["steps"][0]
        .as_object_mut()
        .unwrap()
        .remove("transaction");
    let steps = check(&transfer, &order).unwrap();
    assert!(matches!(
        steps[0].action,
        Action::Tron {
            transaction: None,
            fee: MAX_TRON_FEE,
            ..
        }
    ));
}
