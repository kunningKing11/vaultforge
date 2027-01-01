use super::*;

const WALLET: &str = "0x1111111111111111111111111111111111111111";
const ROUTER: &str = "0x2222222222222222222222222222222222222222";
const INPUT: &str = "0x3333333333333333333333333333333333333333";
const OTHER: &str = "0x4444444444444444444444444444444444444444";
const SOL: &str = "HAgk14JpMQLgt6rVgv7cBQFJWFto5Dqxi472uT3DKpqk";
const MINT: &str = "EPjFWdd5AufqSSqeM2qN1xzybapC8G4wEGGkZwyTDt1v";
const OTHER_MINT: &str = "So11111111111111111111111111111111111111112";

fn transfer(token: Option<&str>) -> Transfer {
    Transfer {
        network: "ethereum".into(),
        sender: WALLET.into(),
        token: token.map(Into::into),
        decimals: 6,
        amount: 100,
        native_fee: 5,
        output: None,
        held: vec![OTHER.into()],
    }
}

fn word(address: &str) -> String {
    format!("0x{:0>64}", bare(address))
}

fn log(address: &str, event: &str, from: &str, to: &str, value: u128) -> Value {
    json!({"address":address,"topics":[format!("0x{}", topic(event)), word(from), word(to)],
        "data":format!("0x{value:064x}")})
}

fn moved(token: &str, from: &str, to: &str, value: u128) -> Value {
    log(token, "Transfer(address,address,uint256)", from, to, value)
}

fn approved(token: &str, spender: &str, value: u128) -> Value {
    log(
        token,
        "Approval(address,address,uint256)",
        WALLET,
        spender,
        value,
    )
}

fn effects(transfer: &Transfer, logs: &[Value]) -> Result<Effects, String> {
    check_logs(transfer, &[bare(ROUTER)], logs.iter())
}

fn read(value: u128) -> Value {
    json!({"status":"0x1","returnData":format!("0x{value:064x}"),"logs":[],"gasUsed":"0x1"})
}

fn token_data(mint: &str, owner: &str, amount: u64, delegate: bool) -> Value {
    let mut data = vec![0u8; 165];
    data[..32].copy_from_slice(&bs58::decode(mint).into_vec().unwrap());
    data[32..64].copy_from_slice(&bs58::decode(owner).into_vec().unwrap());
    data[64..72].copy_from_slice(&amount.to_le_bytes());
    data[72] = u8::from(delegate);
    data[108] = 1;
    let wrapped = if mint == WRAPPED_SOL { amount } else { 0 };
    json!({"owner":TOKEN_PROGRAMS[0],"lamports":2_039_280 + wrapped,"data":[STANDARD.encode(data),"base64"]})
}

fn tron_call(value: u128) -> EvmCall {
    EvmCall {
        to: "TN3W4H6rK2ce4vX9YnFQHwKENnHjoxb3m9".into(),
        value,
        data: vec![1],
    }
}

fn sol(lamports: u64) -> Value {
    json!({"owner":"11111111111111111111111111111111","lamports":lamports,"data":["","base64"]})
}

#[test]
fn batched_dry_runs_follow_the_same_rules() {
    let mut transfer = transfer(Some(INPUT));
    transfer.held.clear();
    transfer.output = Some((None, 50));
    let call = EvmCall {
        to: ROUTER.into(),
        value: 5,
        data: vec![0xde, 0xad],
    };
    let request = evm_request(&transfer, &[(call, 0)]).unwrap();
    let batch = batch_request(&request).unwrap();
    let code = batch["params"][2]["stateOverrides"][WALLET]["code"]
        .as_str()
        .unwrap();
    // Three calls of 65 bytes sit between the guard and the stop, then the data.
    assert_eq!(code.len(), 2 + 2 * (8 + 3 * 65 + 1 + 36 + 2 + 36));
    assert!(code.starts_with("0x333014600757005b"));
    let read = |value: u128| {
        json!({"type":"CALL","from":WALLET,"to":INPUT,"value":"0x0","gasUsed":"0x1",
        "input":request["params"][0]["blockStateCalls"][0]["calls"][0]["input"],"output":format!("0x{value:064x}")})
    };
    let trace = |paid: &str| {
        json!({"type":"CALL","calls":[read(100), {"type":"CALL","from":WALLET,"to":ROUTER,"value":"0x5",
            "input":"0xdead","gasUsed":"0x64","calls":[
                {"type":"CALL","from":ROUTER,"to":INPUT,"value":"0x0","logs":[moved(INPUT, WALLET, ROUTER, 100)]},
                {"type":"CALL","from":ROUTER,"to":WALLET,"value":"0x63","error":"reverted"},
                {"type":"DELEGATECALL","from":ROUTER,"to":OTHER,"value":"0x5"},
                {"type":"CALL","from":ROUTER,"to":WALLET,"value":paid}]}, read(0)]})
    };
    let check = |trace: &Value| check_evm(&transfer, &[], 1, &batch_result(&request, trace)?);
    assert_eq!(check(&trace("0x37")), Ok(vec![21_132]));
    assert!(check(&trace("0x36")).unwrap_err().contains("minimum"));
    for (pointer, value) in [
        ("/calls/1/to", json!(OTHER)),
        ("/calls/1/input", json!("0xbeef")),
        ("/calls/1/value", json!("0x0")),
        ("/calls/1/error", json!("reverted")),
        ("/calls/1/calls/2/type", json!("NEW")),
        ("/calls/1/calls/0/logs/0/address", json!(OTHER)),
        ("/calls/2", Value::Null),
        ("/error", json!("out of gas")),
    ] {
        let mut bad = trace("0x37");
        match pointer.rsplit_once('/').unwrap() {
            (parent, "error") => bad.pointer_mut(parent).unwrap()["error"] = value,
            _ => *bad.pointer_mut(pointer).unwrap() = value,
        }
        assert!(check(&bad).is_err(), "{pointer}");
    }
}

#[test]
fn evm_balances_catch_moves_without_events() {
    let mut transfer = transfer(Some(INPUT));
    transfer.output = Some((Some(ROUTER.into()), 50));
    // Watched order: input, output, then other held tokens.
    let call = json!({"status":"0x1","returnData":"0x","gasUsed":"0x5208","logs":[moved(INPUT, WALLET, ROUTER, 100)]});
    let result = |after: [u128; 3]| {
        let calls: Vec<Value> = [read(100), read(0), read(9), call.clone()]
            .into_iter()
            .chain(after.map(read))
            .collect();
        json!([{"calls":calls}])
    };
    let check = |value: &Value| check_evm(&transfer, &[], 1, value);
    assert_eq!(check(&result([0, 50, 9])).unwrap(), vec![21_000]);
    assert!(check(&result([0, 49, 9])).is_err());
    assert!(check(&result([0, 50, 8])).is_err());
    let mut reverted = result([0, 50, 9]);
    reverted[0]["calls"][3]["status"] = json!("0x0");
    assert!(check(&reverted).is_err());
    let mut partial = result([0, 50, 9]);
    partial[0]["calls"].as_array_mut().unwrap().pop();
    assert!(check(&partial).is_err());
}

#[test]
fn evm_native_output_must_reach_the_minimum() {
    let mut transfer = transfer(Some(INPUT));
    transfer.held.clear();
    transfer.output = Some((None, 50));
    let result = |paid: u128| {
        json!([{"calls":[read(100), {"status":"0x1","returnData":"0x","gasUsed":"0x1","logs":[
            moved(INPUT, WALLET, ROUTER, 100), moved(NATIVE, ROUTER, WALLET, paid)]}, read(0)]}])
    };
    check_evm(&transfer, &[], 1, &result(50)).unwrap();
    assert!(check_evm(&transfer, &[], 1, &result(49)).is_err());
}

#[test]
fn gas_ceilings_ignore_networks_that_bill_the_whole_limit() {
    assert_eq!(gas_ceiling(100_000, 0), 200_000);
    assert_eq!(gas_ceiling(100_000, 500_000), 500_000);
    assert_eq!(gas_ceiling(CALL_GAS, 500_000), 500_000);
    assert_eq!(gas_ceiling(CALL_GAS, 0), u128::from(CALL_GAS));
}

#[test]
fn logs_allow_only_the_reviewed_input_and_approval() {
    let token = transfer(Some(INPUT));
    effects(
        &token,
        &[
            approved(INPUT, ROUTER, 100),
            moved(INPUT, WALLET, ROUTER, 100),
            approved(INPUT, ROUTER, 0),
            moved(NATIVE, WALLET, ROUTER, 5),
            moved(OTHER, ROUTER, WALLET, 9),
        ],
    )
    .unwrap();
    // Change returned by the router does not count as spent.
    effects(
        &token,
        &[
            moved(INPUT, WALLET, ROUTER, 110),
            moved(INPUT, ROUTER, WALLET, 10),
        ],
    )
    .unwrap();
    let mut nft = moved(OTHER, WALLET, ROUTER, 1);
    nft["topics"]
        .as_array_mut()
        .unwrap()
        .push(json!(word("0x01")));
    let all = log(
        OTHER,
        "ApprovalForAll(address,address,bool)",
        WALLET,
        ROUTER,
        1,
    );
    for bad in [
        moved(INPUT, WALLET, ROUTER, 101),
        moved(OTHER, WALLET, ROUTER, 1),
        moved(NATIVE, WALLET, ROUTER, 6),
        approved(INPUT, ROUTER, 101),
        approved(INPUT, ROUTER, u128::MAX),
        approved(INPUT, OTHER, 100),
        approved(OTHER, ROUTER, 1),
        nft,
        all,
        json!({"address":OTHER}),
    ] {
        assert!(
            effects(&token, std::slice::from_ref(&bad)).is_err(),
            "{bad}"
        );
    }
    effects(&transfer(None), &[moved(NATIVE, WALLET, ROUTER, 100)]).unwrap();
    assert!(effects(&transfer(None), &[moved(NATIVE, WALLET, ROUTER, 101)]).is_err());
}

#[test]
fn solana_accounts_keep_their_owner_and_other_balances() {
    let mut transfer = transfer(Some(MINT));
    transfer.network = "solana".into();
    transfer.sender = SOL.into();
    let keys = vec![SOL.to_string(), "input".into(), "other".into()];
    let before = [
        sol(1_000_000),
        token_data(MINT, SOL, 100, false),
        token_data(OTHER_MINT, SOL, 7, false),
    ];
    let check = |after: [Value; 3]| {
        check_solana_accounts(
            &transfer,
            &Landed::default(),
            &keys,
            &before,
            &after,
            5000,
            true,
        )
    };
    let good = [
        sol(900_000),
        token_data(MINT, SOL, 0, false),
        token_data(OTHER_MINT, SOL, 7, false),
    ];
    assert_eq!(check(good.clone()).unwrap(), 99_995);
    let with = |index: usize, value: Value| {
        let mut after = good.clone();
        after[index] = value;
        after
    };
    assert!(check(with(2, token_data(OTHER_MINT, SOL, 6, false))).is_err());
    assert!(check(with(2, Value::Null)).is_err());
    assert!(check(with(1, token_data(MINT, MINT, 0, false))).is_err());
    assert!(check(with(1, token_data(MINT, SOL, 0, true))).is_err());
    assert!(check(with(0, json!({"owner":MINT,"lamports":900_000}))).is_err());
    let rich = [sol(100_000_000), before[1].clone(), before[2].clone()];
    let drained = check_solana_accounts(
        &transfer,
        &Landed::default(),
        &keys,
        &rich,
        &good,
        5000,
        true,
    );
    assert!(drained.unwrap_err().contains("more SOL"));
}

/// Serves a wallet swapping the input for a middle token, then for the output.
struct Chain {
    bundle: Value,
    accounts: [Value; 4],
    calls: std::sync::Mutex<Vec<String>>,
}

impl SolanaRpc for Chain {
    async fn swap_rpc(&self, method: &str, params: Value) -> Result<Value, String> {
        self.calls.lock().unwrap().push(method.into());
        Ok(match method {
            "isBlockhashValid" => json!({"value":true}),
            "getMultipleAccounts" => {
                let names = params[0].as_array().unwrap();
                let list: Vec<Value> = names
                    .iter()
                    .map(|name| match ROUTE_KEYS.iter().position(|key| name == key) {
                        Some(index) => self.accounts[index].clone(),
                        None => json!({"owner":"BPFLoaderUpgradeab1e11111111111111111111111","lamports":1,"data":["","base64"]}),
                    })
                    .collect();
                json!({"value":list})
            }
            "simulateBundle" => {
                // Accounts come back in the order they were asked for.
                let names = params[1]["preExecutionAccountsConfigs"][0]["addresses"]
                    .as_array()
                    .unwrap();
                let mut bundle = self.bundle.clone();
                for result in bundle["value"]["transactionResults"]
                    .as_array_mut()
                    .into_iter()
                    .flatten()
                {
                    for field in ["preExecutionAccounts", "postExecutionAccounts"] {
                        if result[field].is_array() {
                            let list: Vec<Value> = names
                                .iter()
                                .map(|name| {
                                    let index = ROUTE_KEYS.iter().position(|key| name == key);
                                    result[field][index.unwrap()].clone()
                                })
                                .collect();
                            result[field] = json!(list);
                        }
                    }
                }
                bundle
            }
            _ => return Err("unexpected".into()),
        })
    }
}

const MIDDLE: &str = "Es9vMFrzaCERmJfrF4H2FYD4KCoNkY11McCe8BenwNYB";
const ROUTE_KEYS: [&str; 4] = [
    SOL,
    "9xQeWvG816bUx9EPjHmaT23yvVM2ZWbrrpZb9PusVFin",
    "9WzDXwBbmkg8ZTbNMqUxvQRAyrZzDsGYdLVL9zYtAWWM",
    "H8sMJSCQxfKiFTCfDR3DUMLPwcRbM61LGFJ8N4dK3WjS",
];

fn route_accounts(lamports: u64, input: u64, middle: u64, output: u64) -> [Value; 4] {
    [
        sol(lamports),
        token_data(MINT, SOL, input, false),
        token_data(MIDDLE, SOL, middle, false),
        token_data(OTHER_MINT, SOL, output, false),
    ]
}

fn route() -> (Transfer, VersionedTransaction, String) {
    use solana_instruction::{AccountMeta, Instruction};
    let key = |name: &str| crate::tx::swap_solana::key(name).unwrap();
    let mut transfer = transfer(Some(MINT));
    transfer.network = "solana".into();
    transfer.sender = SOL.into();
    transfer.native_fee = 0;
    transfer.output = Some((Some(OTHER_MINT.into()), 50));
    let accounts = ROUTE_KEYS[1..]
        .iter()
        .map(|name| AccountMeta::new(key(name), false))
        .collect();
    let instruction = Instruction {
        program_id: key(crate::tx::swap_solana::JUPITER),
        accounts,
        data: vec![1],
    };
    let message = solana_message::v0::Message::try_compile(
        &key(SOL),
        &[instruction],
        &[],
        Default::default(),
    )
    .unwrap();
    let transaction = VersionedTransaction {
        signatures: vec![Default::default()],
        message: solana_message::VersionedMessage::V0(message),
    };
    let raw = STANDARD.encode(wincode::serialize(&transaction).unwrap());
    (transfer, transaction, raw)
}

fn bundle(stages: &[[Value; 4]]) -> Value {
    let results: Vec<Value> = stages[1..]
        .iter()
        .map(|after| json!({"err":null,"fee":5000,"preExecutionAccounts":stages[0],"postExecutionAccounts":after}))
        .collect();
    json!({"context":{"slot":10},"value":{"summary":"succeeded","transactionResults":results}})
}

fn simulated(
    chain: &Chain,
    transfer: &Transfer,
    landed: &Landed,
    queue: &[(&VersionedTransaction, &str)],
    signed: usize,
) -> Result<(u128, u128), String> {
    tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap()
        .block_on(solana(chain, transfer, landed, queue, signed))
}

#[test]
fn solana_closed_accounts_are_not_handed_over() {
    let (transfer, transaction, raw) = route();
    let run = |middle: u64, lamports: u64| {
        let start = route_accounts(1_000_000, 100, middle, 0);
        let mut end = route_accounts(lamports, 0, 0, 50);
        // How a live node shows an account that was closed.
        end[2] = sol(0);
        let chain = Chain {
            bundle: bundle(&[start.clone(), end]),
            accounts: start,
            calls: Default::default(),
        };
        let queue = [(&transaction, raw.as_str())];
        simulated(&chain, &transfer, &Landed::default(), &queue, 0)
    };
    assert_eq!(run(0, 995_000 + 2_039_280), Ok((5000, 5000)));
    // Closing an account that still held tokens is a loss.
    assert!(run(9, 995_000 + 2_039_280).is_err());
}

#[test]
fn solana_dependent_transactions_are_checked_as_one_order() {
    let (transfer, transaction, raw) = route();
    let queue = [(&transaction, raw.as_str()), (&transaction, raw.as_str())];
    let start = route_accounts(1_000_000, 100, 7, 0);
    let middle = route_accounts(995_000, 0, 97, 0);
    let end = route_accounts(980_000, 0, 7, 50);
    let run = |stages: [[Value; 4]; 3], signed| {
        let chain = Chain {
            bundle: bundle(&stages),
            accounts: stages[0].clone(),
            calls: Default::default(),
        };
        simulated(&chain, &transfer, &Landed::default(), &queue, signed)
    };
    assert_eq!(
        run([start.clone(), middle.clone(), end.clone()], 0),
        Ok((5000, 20_000))
    );
    // With the first one signed, only the second one's cost is still ahead.
    assert_eq!(
        run([start.clone(), middle.clone(), end.clone()], 1),
        Ok((15_000, 15_000))
    );
    for (after_first, after_last) in [
        // Too little output, more of the middle token than it produced, and an
        // overspend that is hidden again by the last transaction.
        (middle.clone(), route_accounts(980_000, 0, 7, 49)),
        (middle.clone(), route_accounts(980_000, 0, 6, 50)),
        (route_accounts(995_000, 0, 6, 0), end.clone()),
    ] {
        assert!(run([start.clone(), after_first, after_last], 0).is_err());
    }
    let six = vec![queue[0]; 6];
    let chain = Chain {
        bundle: json!({}),
        accounts: start.clone(),
        calls: Default::default(),
    };
    assert!(simulated(&chain, &transfer, &Landed::default(), &six, 0).is_err());
    assert!(chain.calls.lock().unwrap().is_empty());
}

#[test]
fn solana_failed_or_stale_bundles_are_refused() {
    let (transfer, transaction, raw) = route();
    let queue = [(&transaction, raw.as_str()), (&transaction, raw.as_str())];
    let start = route_accounts(1_000_000, 100, 0, 0);
    let good = bundle(&[
        start.clone(),
        route_accounts(995_000, 0, 90, 0),
        route_accounts(990_000, 0, 0, 50),
    ]);
    let run = |bundle: Value| {
        let chain = Chain {
            bundle,
            accounts: start.clone(),
            calls: Default::default(),
        };
        let landed = Landed {
            slot: 10,
            ..Default::default()
        };
        simulated(&chain, &transfer, &landed, &queue, 0)
    };
    run(good.clone()).unwrap();
    for (pointer, value) in [
        ("/context/slot", json!(9)),
        ("/value/summary", json!({"failed":{}})),
        ("/value/transactionResults/1/err", json!("x")),
        ("/value/transactionResults/1/fee", Value::Null),
        (
            "/value/transactionResults/1/postExecutionAccounts",
            Value::Null,
        ),
        ("/value/transactionResults", json!([])),
    ] {
        let mut bad = good.clone();
        *bad.pointer_mut(pointer).unwrap() = value;
        assert!(run(bad).is_err(), "{pointer}");
    }
}

#[test]
fn solana_landed_transactions_count_toward_the_reviewed_amount() {
    let (transfer, transaction, raw) = route();
    let balance = |mint: &str, owner: &str, amount: u64| json!({"accountIndex":if mint == MINT { 1 } else { 2 },"mint":mint,"owner":owner,"uiTokenAmount":{"amount":amount.to_string()}});
    let proof = json!({"slot":9,"transaction":{"signatures":["sig"],"message":{"accountKeys":[{"pubkey":SOL}]}},
        "meta":{"err":null,"fee":5000,"preBalances":[1_000_000,9,0],"postBalances":[995_000,9,9],
            "preTokenBalances":[balance(MINT, SOL, 130), balance(MINT, MIDDLE, 9)],
            "postTokenBalances":[balance(MINT, SOL, 30), balance(MIDDLE, SOL, 90)]}});
    let mut landed = Landed::default();
    landed.add(&proof, "sig", SOL).unwrap();
    assert!(Landed::default().add(&proof, "other", SOL).is_err());
    assert!(Landed::default().add(&proof, "sig", MIDDLE).is_err());
    assert!(Landed::default().add(&Value::Null, "sig", SOL).is_err());
    let queue = [(&transaction, raw.as_str())];
    let run = |after: [Value; 4]| {
        let start = route_accounts(995_000, 30, 90, 0);
        let chain = Chain {
            bundle: bundle(&[start.clone(), after]),
            accounts: start,
            calls: Default::default(),
        };
        simulated(&chain, &transfer, &landed, &queue, 0)
    };
    assert_eq!(run(route_accounts(990_000, 30, 0, 50)), Ok((5000, 5000)));
    // The first transaction already used the whole reviewed amount.
    let error = run(route_accounts(990_000, 29, 0, 50)).unwrap_err();
    assert!(error.contains("more than the reviewed amount"));
    assert!(run(route_accounts(990_000, 30, 0, 49)).is_err());
}

#[test]
fn solana_other_accounts_naming_the_wallet_cannot_change() {
    let (transfer, transaction, raw) = route();
    const STAKE: &str = "Stake11111111111111111111111111111111111111";
    let account = |owner: &str, controller: &str, lamports: u64| {
        let mut data = vec![0u8; 200];
        data[44..76].copy_from_slice(&bs58::decode(controller).into_vec().unwrap());
        json!({"owner":owner,"lamports":lamports,"data":[STANDARD.encode(data),"base64"]})
    };
    // One of the route's accounts is a stake account instead of a token account.
    let run = |before: Value, after: Value| {
        let mut start = route_accounts(1_000_000, 100, 0, 0);
        let mut end = route_accounts(995_000, 0, 0, 50);
        start[2] = before;
        end[2] = after;
        let chain = Chain {
            bundle: bundle(&[start.clone(), end]),
            accounts: start,
            calls: Default::default(),
        };
        let queue = [(&transaction, raw.as_str())];
        simulated(&chain, &transfer, &Landed::default(), &queue, 0)
    };
    let stake = account(STAKE, SOL, 900);
    assert!(run(stake.clone(), stake.clone()).is_ok());
    assert!(run(stake.clone(), account(STAKE, SOL, 901)).is_ok());
    for after in [
        account(STAKE, SOL, 899),
        account(STAKE, MIDDLE, 900),
        account(crate::tx::swap_solana::JUPITER, SOL, 900),
        Value::Null,
    ] {
        let error = run(stake.clone(), after).unwrap_err();
        assert!(error.contains("another account your wallet controls"));
    }
    // A mint the wallet controls is not a token account, so the same rule holds.
    let mint = |controller: &str| {
        let data = [
            &[1, 0, 0, 0][..],
            &bs58::decode(controller).into_vec().unwrap(),
            &[0; 46],
        ]
        .concat();
        json!({"owner":TOKEN_PROGRAMS[0],"lamports":9,"data":[STANDARD.encode(data),"base64"]})
    };
    assert!(run(mint(SOL), mint(SOL)).is_ok());
    assert!(run(mint(SOL), mint(MIDDLE)).is_err());
}

#[test]
fn solana_same_chain_output_must_reach_the_minimum() {
    let mut transfer = transfer(None);
    transfer.network = "solana".into();
    transfer.sender = SOL.into();
    transfer.output = Some((Some(MINT.into()), 50));
    let keys = vec![SOL.to_string(), "output".into()];
    let before = [sol(1_000_000), Value::Null];
    let check = |amount: u64| {
        let after = [sol(994_900), token_data(MINT, SOL, amount, false)];
        check_solana_accounts(
            &transfer,
            &Landed::default(),
            &keys,
            &before,
            &after,
            5000,
            true,
        )
    };
    assert_eq!(check(50).unwrap(), 5000);
    assert!(check(49).is_err());
}

#[test]
fn solana_single_transactions_use_balances_from_the_same_simulation() {
    let (transfer, transaction, raw) = route();
    let chain = Chain {
        // The separate account read is older and misses 20 incoming tokens.
        accounts: route_accounts(1_000_000, 100, 0, 0),
        bundle: bundle(&[
            route_accounts(1_000_000, 120, 0, 0),
            route_accounts(995_000, 0, 0, 50),
        ]),
        calls: Default::default(),
    };
    let queue = [(&transaction, raw.as_str())];
    let error = simulated(&chain, &transfer, &Landed::default(), &queue, 0).unwrap_err();
    assert!(error.contains("more than the reviewed amount"));
}

#[test]
fn solana_token_accounts_cannot_leak_allowance_or_rent() {
    let (transfer, _, _) = route();
    let keys = vec![SOL.to_string(), "spare".into()];
    let approved = |amount: u64| {
        let mut account = token_data(MIDDLE, SOL, 7, true);
        let mut data = STANDARD
            .decode(account["data"][0].as_str().unwrap())
            .unwrap();
        data[121..129].copy_from_slice(&amount.to_le_bytes());
        account["data"][0] = json!(STANDARD.encode(data));
        account
    };
    let check = |before: Value, after: Value, lamports: u64| {
        check_solana_accounts(
            &transfer,
            &Landed::default(),
            &keys,
            &[sol(5_000_000), before],
            &[sol(lamports), after],
            5000,
            false,
        )
    };
    assert!(check(approved(5), approved(5), 4_995_000).is_ok());
    assert!(check(approved(5), approved(4), 4_995_000).is_ok());
    assert!(check(approved(5), approved(6), 4_995_000).is_err());
    // Rent from a closed account is free only when it comes back to the wallet.
    let empty = token_data(MINT, SOL, 0, false);
    assert_eq!(check(empty.clone(), Value::Null, 7_034_280), Ok(5000));
    assert_eq!(check(empty, Value::Null, 4_995_000), Ok(2_044_280));
    assert_eq!(rent_change(WRAPPED_SOL, (150, 50), (100, 0)), 0);
    assert_eq!(rent_change(WRAPPED_SOL, (150, 50), (0, 0)), -100);
}

#[test]
fn tron_same_chain_output_must_reach_the_minimum() {
    let sender = "TR7NHqjeKQxGTCi8q8ZY4pL8otSzgjLj6t";
    let token = "TN3W4H6rK2ce4vX9YnFQHwKENnHjoxb3m9";
    let id = |address: &str| account("tron", address).unwrap();
    let hex = |address: &str| crate::providers::tron::tron_address_to_hex(address).unwrap();
    let mut transfer = transfer(None);
    transfer.network = "tron".into();
    transfer.sender = sender.into();
    let paid = |tokens: u128, trx: u64| {
        json!({"result":{"result":true},"transaction":{"ret":[{}]},"logs":[{"address":id(token),
            "topics":[topic("Transfer(address,address,uint256)"), format!("{:0>64}", bare(ROUTER)), format!("{:0>64}", id(sender))],
            "data":format!("{tokens:064x}")}],
            "internal_transactions":[{"caller_address":hex(token),"transferTo_address":hex(sender),
                "callValueInfo":[{"callValue":trx}]}]})
    };
    let check = |output: Option<&str>, value: u128, result: &Value, last: bool| {
        let mut transfer = transfer.clone();
        transfer.output = Some((output.map(Into::into), 50));
        check_tron(&transfer, &tron_call(value), &[], result, last)
    };
    assert!(check(Some(token), 0, &paid(50, 0), true).is_ok());
    assert!(check(Some(token), 0, &paid(49, 90), true).is_err());
    assert!(check(None, 0, &paid(0, 50), true).is_ok());
    assert!(check(None, 0, &paid(90, 49), true).is_err());
    // TRX that only comes back from the call's own value is not output.
    assert!(check(None, 10, &paid(0, 59), true).is_err());
    // An approval before the swap returns nothing yet.
    assert!(check(Some(token), 0, &paid(0, 0), false).is_ok());
    let silent = json!({"result":{"result":true},"transaction":{"ret":[{}]}});
    assert!(check(Some(token), 0, &silent, true).is_err());
}

#[test]
fn tron_simulation_reads_unprefixed_logs() {
    let sender = "TR7NHqjeKQxGTCi8q8ZY4pL8otSzgjLj6t";
    let other = "TN3W4H6rK2ce4vX9YnFQHwKENnHjoxb3m9";
    let mut transfer = transfer(Some(other));
    transfer.network = "tron".into();
    transfer.sender = sender.into();
    let id = |address: &str| account("tron", address).unwrap();
    let result = |token: &str, value: u128| {
        json!({"result":{"result":true},"transaction":{"ret":[{}]},"logs":[{"address":token,
            "topics":[topic("Transfer(address,address,uint256)"), format!("{:0>64}", id(sender)), format!("{:0>64}", bare(ROUTER))],
            "data":format!("{value:064x}")}]})
    };
    let call = tron_call(0);
    let check = |result: &Value| check_tron(&transfer, &call, &[], result, true);
    check(&result(&id(other), 100)).unwrap();
    assert!(check(&result(&id(other), 101)).is_err());
    assert!(check(&result(&bare(OTHER), 1)).is_err());
    let failed = json!({"result":{"result":true},"transaction":{"ret":[{"ret":"FAILED"}]}});
    assert!(check(&failed).is_err());
}
