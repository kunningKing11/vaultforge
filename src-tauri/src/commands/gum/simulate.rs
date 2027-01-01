//! Predicts what unsigned router calls do to the wallet and refuses anything
//! beyond the reviewed input. Missing or partial evidence is a refusal.
use super::plan::{TOKEN_PROGRAMS, Transfer, account};
use crate::{
    swap_solana::SolanaRpc,
    tx::evm::{EvmCall, evm_address_word},
};
use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::{Value, json};
use sha3::{Digest, Keccak256};
use solana_transaction::versioned::VersionedTransaction;
use std::collections::HashMap;

/// The pseudo-token that `traceTransfers` reports native coin moves under.
const NATIVE: &str = "eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee";
const MAX_HELD_TOKENS: usize = 60;
const READ_GAS: u64 = 300_000;
const CALL_GAS: u64 = 3_000_000;
/// Gas for a whole batched dry run, below common node limits.
const BATCH_GAS: u64 = 30_000_000;
/// Fees and account rent a Solana route may use beyond its quoted fee.
const MAX_SOLANA_COST: u128 = 50_000_000;
/// Most transactions one Solana bundle can hold.
const MAX_BUNDLE: usize = 5;

/// Highest gas a later call may need. Networks that bill the whole limit report
/// it as used, so the order's own limit is the better bound there.
pub(super) fn gas_ceiling(used: u64, hint: u64) -> u128 {
    if hint > 0 && used >= CALL_GAS.max(hint) {
        u128::from(hint)
    } else if used >= CALL_GAS {
        u128::from(used)
    } else {
        (u128::from(used) * 2).max(u128::from(hint))
    }
}

fn bare(value: &str) -> String {
    value
        .strip_prefix("0x")
        .unwrap_or(value)
        .to_ascii_lowercase()
}

/// Amounts above `u128` are treated as unlimited.
fn amount(word: &str) -> Result<u128, String> {
    let word = bare(word);
    if word.len() > 64 || !word.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("Invalid simulated amount".into());
    }
    let digits = word.trim_start_matches('0');
    if digits.len() > 32 {
        return Ok(u128::MAX);
    }
    Ok(u128::from_str_radix(digits, 16).unwrap_or(0))
}

fn topic(signature: &str) -> String {
    hex::encode(Keccak256::digest(signature))
}

#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Effects {
    pub(super) native_out: u128,
    pub(super) native_in: u128,
}

/// Every transfer out of the wallet must be the reviewed input, and every
/// permission it grants must be the approval the order declared.
pub(super) fn check_logs<'a>(
    transfer: &Transfer,
    spenders: &[String],
    logs: impl Iterator<Item = &'a Value>,
) -> Result<Effects, String> {
    let wallet = account(&transfer.network, &transfer.sender)?;
    let input = transfer
        .token
        .as_deref()
        .map(|token| account(&transfer.network, token))
        .transpose()?;
    let wallet_word = format!("{wallet:0>64}");
    let move_topic = topic("Transfer(address,address,uint256)");
    let approval = topic("Approval(address,address,uint256)");
    let others = [
        topic("ApprovalForAll(address,address,bool)"),
        topic("Approval(address,address,address,uint160,uint48)"),
        topic("Permit(address,address,address,uint160,uint48,uint48)"),
    ];
    let multi = [
        topic("TransferSingle(address,address,address,uint256,uint256)"),
        topic("TransferBatch(address,address,address,uint256[],uint256[])"),
    ];
    let mut effects = Effects::default();
    let (mut sent, mut returned) = (0u128, 0u128);
    let overflow = "Simulated amount is too large";
    for log in logs {
        let topics: Vec<String> = log["topics"]
            .as_array()
            .ok_or("Simulated log is incomplete")?
            .iter()
            .map(|t| t.as_str().map(bare).ok_or("Simulated log is incomplete"))
            .collect::<Result<_, _>>()?;
        let Some(name) = topics.first() else { continue };
        let address = bare(
            log["address"]
                .as_str()
                .ok_or("Simulated log is incomplete")?,
        );
        let address = &address[address.len().saturating_sub(40)..];
        let data = log["data"].as_str().unwrap_or_default();
        let from_wallet = topics.get(1) == Some(&wallet_word);
        if *name == move_topic {
            let to_wallet = topics.get(2) == Some(&wallet_word);
            if !from_wallet && !to_wallet {
                continue;
            }
            if topics.len() != 3 {
                if from_wallet {
                    return Err("This route would move an NFT out of your wallet".into());
                }
                continue;
            }
            let value = amount(data)?;
            let (out, back) = if address == NATIVE {
                (&mut effects.native_out, &mut effects.native_in)
            } else if Some(address) == input.as_deref() {
                (&mut sent, &mut returned)
            } else if from_wallet && !to_wallet && value > 0 {
                return Err("This route would move another token out of your wallet".into());
            } else {
                continue;
            };
            if from_wallet {
                *out = out.checked_add(value).ok_or(overflow)?;
            }
            if to_wallet {
                *back = back.checked_add(value).ok_or(overflow)?;
            }
        } else if *name == approval && from_wallet {
            let spender = topics.get(2).map(|t| &t[t.len().saturating_sub(40)..]);
            let value = amount(data)?;
            if topics.len() != 3
                || (value > 0
                    && (Some(address) != input.as_deref()
                        || value > transfer.amount
                        || !spenders.iter().any(|s| Some(s.as_str()) == spender)))
            {
                return Err("This route would grant an unreviewed token permission".into());
            }
        } else if (others.contains(name) && from_wallet)
            || (multi.contains(name) && topics.get(2) == Some(&wallet_word))
        {
            return Err("This route would grant or move assets outside the review".into());
        }
    }
    if sent.saturating_sub(returned) > transfer.amount
        || effects.native_out.saturating_sub(effects.native_in) > transfer.native_cap()
    {
        return Err("This route would spend more than the reviewed amount".into());
    }
    Ok(effects)
}

fn watched(transfer: &Transfer) -> Vec<String> {
    let output = transfer
        .output
        .as_ref()
        .and_then(|(token, _)| token.as_ref());
    let mut seen = vec![];
    for token in transfer.token.iter().chain(output).chain(&transfer.held) {
        let token = token.to_ascii_lowercase();
        if !seen.contains(&token) && seen.len() < MAX_HELD_TOKENS {
            seen.push(token);
        }
    }
    seen
}

/// Balances of every held token, the router calls, then the balances again.
pub(super) fn evm_request(transfer: &Transfer, calls: &[(EvmCall, u64)]) -> Result<Value, String> {
    let wallet = evm_address_word(&transfer.sender)?;
    let reads: Vec<Value> = watched(transfer)
        .iter()
        .map(|token| {
            json!({"from":transfer.sender,"to":token,"gas":format!("0x{READ_GAS:x}"),
                "input":format!("0x70a08231{}", hex::encode(wallet))})
        })
        .collect();
    let steps = calls.iter().map(|(call, gas)| {
        json!({"from":transfer.sender,"to":call.to,"value":format!("0x{:x}",call.value),
            "gas":format!("0x{:x}",CALL_GAS.max(*gas)),"input":format!("0x{}",hex::encode(&call.data))})
    });
    let all: Vec<Value> = reads
        .iter()
        .cloned()
        .chain(steps)
        .chain(reads.clone())
        .collect();
    Ok(
        json!({"jsonrpc":"2.0","id":1,"method":"eth_simulateV1","params":[
        {"blockStateCalls":[{"calls":all}],"traceTransfers":true,"validation":false},"latest"]}),
    )
}

/// Public endpoints that trace a dry run, for networks without `eth_simulateV1`.
pub(super) fn trace_call_urls(network: &str) -> &'static [&'static str] {
    match network {
        "avalanche_c" => &[
            "https://avalanche.drpc.org",
            "https://avax.api.pocket.network",
        ],
        _ => &[],
    }
}

fn simulated_calls(request: &Value) -> Result<&Vec<Value>, String> {
    request["params"][0]["blockStateCalls"][0]["calls"]
        .as_array()
        .ok_or_else(|| "Simulation request is incomplete".into())
}

fn bytes(value: &Value) -> Result<Vec<u8>, String> {
    hex::decode(bare(value.as_str().unwrap_or_default()))
        .map_err(|_| "Simulation request is invalid".into())
}

/// The same calls as one traced dry run. Only inside that dry run, the wallet's
/// address holds a script that makes each call in order, so calls share state
/// and contracts still see the wallet as their caller.
pub(super) fn batch_request(request: &Value) -> Result<Value, String> {
    // CALLER ADDRESS EQ PUSH1 7 JUMPI STOP JUMPDEST: accept incoming coin.
    const START: [u8; 8] = [0x33, 0x30, 0x14, 0x60, 0x07, 0x57, 0x00, 0x5b];
    const CALL_SIZE: usize = 65;
    let calls = simulated_calls(request)?;
    let push3 = |value: usize| {
        let word = u32::try_from(value)
            .ok()
            .filter(|value| *value < 1 << 24)
            .ok_or("This route is too large to simulate")?
            .to_be_bytes();
        Ok::<_, String>([0x62, word[1], word[2], word[3]])
    };
    let mut code = START.to_vec();
    let mut data = vec![];
    let start = START.len() + calls.len() * CALL_SIZE + 1;
    for call in calls {
        let input = bytes(&call["input"])?;
        let to = bytes(&call["to"])?;
        if to.len() != 20 {
            return Err("Simulation request is invalid".into());
        }
        let quantity = |field: &str| amount(call[field].as_str().unwrap_or("0x0"));
        let gas = usize::try_from(quantity("gas")?).map_err(|_| "Simulation gas is too large")?;
        // CODECOPY(0, offset, size)
        code.extend(push3(input.len())?);
        code.extend(push3(start + data.len())?);
        code.extend([0x60, 0, 0x39]);
        // CALL(gas, to, value, 0, size, 0, 0), then POP
        code.extend([0x60, 0, 0x60, 0]);
        code.extend(push3(input.len())?);
        code.extend([0x60, 0, 0x6f]);
        code.extend(quantity("value")?.to_be_bytes());
        code.push(0x73);
        code.extend(to);
        code.extend(push3(gas)?);
        code.extend([0xf1, 0x50]);
        data.extend(input);
    }
    code.push(0);
    if code.len() != start {
        return Err("Simulation script is invalid".into());
    }
    code.extend(data);
    let wallet = &calls.first().ok_or("Simulation request is incomplete")?["from"];
    let mut overrides = serde_json::Map::new();
    overrides.insert(
        wallet.as_str().unwrap_or_default().to_ascii_lowercase(),
        json!({"code":format!("0x{}", hex::encode(code))}),
    );
    Ok(
        json!({"jsonrpc":"2.0","id":1,"method":"debug_traceCall","params":[
        {"from":wallet,"to":wallet,"gas":format!("0x{BATCH_GAS:x}"),"data":"0x"},"latest",
        {"tracer":"callTracer","tracerConfig":{"withLog":true},"stateOverrides":overrides}]}),
    )
}

/// Turns a batch trace into the reply `eth_simulateV1` gives for `request`.
pub(super) fn batch_result(request: &Value, trace: &Value) -> Result<Value, String> {
    let calls = simulated_calls(request)?;
    let frames = trace["calls"]
        .as_array()
        .filter(|frames| frames.len() == calls.len() && trace.get("error").is_none())
        .ok_or("The network returned an incomplete simulation")?;
    let same = |a: &Value, b: &Value| {
        a.as_str()
            .zip(b.as_str())
            .is_some_and(|(a, b)| a.eq_ignore_ascii_case(b))
    };
    let mut outcomes = vec![];
    for (call, frame) in calls.iter().zip(frames) {
        let value = |source: &Value| amount(source["value"].as_str().unwrap_or("0x0"));
        if frame["type"] != "CALL"
            || !same(&frame["from"], &call["from"])
            || !same(&frame["to"], &call["to"])
            || !same(&frame["input"], &call["input"])
            || value(frame)? != value(call)?
        {
            return Err("The network simulated different calls".into());
        }
        let used = frame["gasUsed"]
            .as_str()
            .ok_or("Simulated gas is missing")
            .map(amount)??;
        // A transaction also pays for itself and its data.
        let gas = used + 21_000 + 16 * bytes(&call["input"])?.len() as u128;
        let failed = frame.get("error").is_some();
        let mut logs = vec![];
        let mut open = vec![frame];
        while let Some(frame) = open.pop() {
            // A reverted call undoes everything inside it.
            if frame.get("error").is_some() {
                continue;
            }
            match frame["type"].as_str() {
                Some("CALL" | "CREATE" | "CREATE2" | "SELFDESTRUCT") => {
                    let moved = value(frame)?;
                    if moved > 0 {
                        let word = |side: &str| {
                            frame[side]
                                .as_str()
                                .map(|address| format!("0x{:0>64}", bare(address)))
                                .ok_or("Simulated transfer is incomplete")
                        };
                        logs.push(json!({"address":format!("0x{NATIVE}"),
                            "topics":[format!("0x{}", topic("Transfer(address,address,uint256)")),
                                word("from")?, word("to")?],
                            "data":format!("0x{moved:064x}")}));
                    }
                }
                Some("DELEGATECALL" | "STATICCALL" | "CALLCODE") => {}
                _ => return Err("Unknown call in the simulation".into()),
            }
            logs.extend(frame["logs"].as_array().into_iter().flatten().cloned());
            open.extend(frame["calls"].as_array().into_iter().flatten());
        }
        outcomes.push(json!({
            "status": if failed { "0x0" } else { "0x1" },
            "returnData": frame["output"].as_str().unwrap_or("0x"),
            "gasUsed": format!("0x{gas:x}"),
            "logs": logs,
        }));
    }
    Ok(json!([{"calls":outcomes}]))
}

/// Returns the gas each router call used once its effects are proven safe.
pub(super) fn check_evm(
    transfer: &Transfer,
    spenders: &[String],
    count: usize,
    result: &Value,
) -> Result<Vec<u64>, String> {
    let tokens = watched(transfer);
    let outcomes = result[0]["calls"]
        .as_array()
        .filter(|calls| calls.len() == count + tokens.len() * 2)
        .ok_or("The network returned an incomplete simulation")?;
    let calls = &outcomes[tokens.len()..tokens.len() + count];
    if calls.iter().any(|call| call["status"] != "0x1") {
        return Err("This route fails when simulated. Nothing was signed.".into());
    }
    let logs: Vec<&Value> = calls
        .iter()
        .map(|call| call["logs"].as_array().ok_or("Simulated logs are missing"))
        .collect::<Result<Vec<_>, _>>()?
        .into_iter()
        .flatten()
        .collect();
    let effects = check_logs(transfer, spenders, logs.into_iter())?;
    let balance = |index: usize| {
        let call = &outcomes[index];
        call["returnData"]
            .as_str()
            .filter(|data| call["status"] == "0x1" && data.len() == 66)
            .map(amount)
            .transpose()
    };
    for (index, token) in tokens.iter().enumerate() {
        let before = balance(index)?;
        let after = balance(tokens.len() + count + index)?;
        let is = |other: Option<&String>| other.is_some_and(|o| o.eq_ignore_ascii_case(token));
        let spendable = if is(transfer.token.as_ref()) {
            transfer.amount
        } else {
            0
        };
        let (before, after) = match (before, after) {
            (Some(before), Some(after)) => (before, after),
            // An unreadable unrelated token was unreadable before the route too.
            (None, _) if spendable == 0 && !is(output_token(transfer)) => continue,
            _ => return Err("A token balance could not be simulated".into()),
        };
        if before.saturating_sub(after) > spendable {
            return Err("This route would reduce another token balance".into());
        }
        if let Some((Some(output), minimum)) = &transfer.output
            && output.eq_ignore_ascii_case(token)
            && after.saturating_sub(before) < *minimum
        {
            return Err("This route would return less than the reviewed minimum".into());
        }
    }
    if let Some((None, minimum)) = &transfer.output
        && effects.native_in.saturating_sub(effects.native_out) < *minimum
    {
        return Err("This route would return less than the reviewed minimum".into());
    }
    calls
        .iter()
        .map(|call| {
            call["gasUsed"]
                .as_str()
                .and_then(|gas| u64::from_str_radix(&bare(gas), 16).ok())
                .ok_or_else(|| "Simulated gas is missing".into())
        })
        .collect()
}

fn output_token(transfer: &Transfer) -> Option<&String> {
    transfer
        .output
        .as_ref()
        .and_then(|(token, _)| token.as_ref())
}

pub(super) fn tron_request(transfer: &Transfer, call: &EvmCall) -> Result<Value, String> {
    let hex_address = crate::providers::tron::tron_address_to_hex;
    Ok(
        json!({"owner_address":hex_address(&transfer.sender)?,"contract_address":hex_address(&call.to)?,
        "data":hex::encode(&call.data),"call_value":u64::try_from(call.value).map_err(|_| "TRX amount is too large")?,
        "visible":false}),
    )
}

/// TRX can only leave through the call's own value, which the plan bounds.
/// Only the `last` call owes the output.
pub(super) fn check_tron(
    transfer: &Transfer,
    call: &EvmCall,
    spenders: &[String],
    result: &Value,
    last: bool,
) -> Result<(), String> {
    if result["result"]["result"] != true || result["transaction"]["ret"][0]["ret"] == "FAILED" {
        return Err("This route fails when simulated. Nothing was signed.".into());
    }
    let none = vec![];
    // The node leaves out `logs` when a call emits nothing.
    let logs = match result.get("logs") {
        None => &none,
        Some(logs) => logs.as_array().ok_or("Simulated logs are invalid")?,
    };
    check_logs(transfer, spenders, logs.iter())?;
    if last && let Some((token, minimum)) = &transfer.output {
        let logs: Vec<Value> = logs
            .iter()
            .map(|log| {
                let address = bare(log["address"].as_str().unwrap_or_default());
                json!({"address":address[address.len().saturating_sub(40)..],
                    "topics":log["topics"],"data":log["data"]})
            })
            .collect();
        // Read the dry run exactly as the landed transaction would be read.
        let owner = crate::providers::tron::tron_address_to_hex(&transfer.sender)?;
        let value = u64::try_from(call.value).map_err(|_| "TRX amount is too large")?;
        let gained = super::settlement::tron_credit(
            &json!({"txID":"","raw_data":{"contract":[{"type":"TriggerSmartContract",
                "parameter":{"value":{"owner_address":owner,"call_value":value}}}]}}),
            &json!({"id":"","log":logs,"internal_transactions":result["internal_transactions"]}),
            "",
            &transfer.sender,
            token.as_deref().unwrap_or("native"),
        )?;
        if gained < *minimum {
            return Err("This route would return less than the reviewed minimum".into());
        }
    }
    Ok(())
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct TokenAccount {
    mint: String,
    owner: String,
    amount: u64,
    delegate: Option<Vec<u8>>,
    delegated: u64,
    close_authority: Option<Vec<u8>>,
}

fn token_state(value: &Value) -> Result<Option<TokenAccount>, String> {
    if !value["owner"]
        .as_str()
        .is_some_and(|owner| TOKEN_PROGRAMS.contains(&owner))
    {
        return Ok(None);
    }
    let data = STANDARD
        .decode(value["data"][0].as_str().ok_or("Missing account data")?)
        .map_err(|_| "Invalid account data")?;
    // Mints are shorter than token accounts, or carry a different type marker.
    if data.len() < 165 || data.get(165).is_some_and(|kind| *kind != 2) {
        return Ok(None);
    }
    let option = |start: usize| {
        (data[start..start + 4] != [0; 4]).then(|| data[start + 4..start + 36].to_vec())
    };
    let number = |start: usize| {
        data[start..start + 8]
            .try_into()
            .map(u64::from_le_bytes)
            .map_err(|_| "Invalid token account")
    };
    Ok(Some(TokenAccount {
        mint: bs58::encode(&data[..32]).into_string(),
        owner: bs58::encode(&data[32..64]).into_string(),
        amount: number(64)?,
        delegate: option(72),
        delegated: number(121)?,
        close_authority: option(129),
    }))
}

/// Whether an account's data names the wallet, as stake, nonce, and mint
/// accounts do for the key that controls them.
fn names_wallet(account: &Value, wallet: &str) -> Result<bool, String> {
    if account.is_null() {
        return Ok(false);
    }
    let data = STANDARD
        .decode(account["data"][0].as_str().ok_or("Missing account data")?)
        .map_err(|_| "Invalid account data")?;
    let key = bs58::decode(wallet)
        .into_vec()
        .map_err(|_| "Invalid Solana address")?;
    Ok(data.windows(key.len()).any(|part| part == key))
}

const WRAPPED_SOL: &str = "So11111111111111111111111111111111111111112";

/// SOL that a token account lost, such as rent paid out when it closes.
/// Wrapped SOL is left out because it counts as a token.
fn rent_change(mint: &str, before: (u64, u64), after: (u64, u64)) -> i128 {
    let rent = |(lamports, tokens): (u64, u64)| {
        let wrapped = if mint == WRAPPED_SOL { tokens } else { 0 };
        i128::from(lamports) - i128::from(wrapped)
    };
    (rent(after) - rent(before)).min(0)
}

/// What an order's landed Solana transactions already did to the wallet.
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Landed {
    /// SOL change, network fees included.
    native: i128,
    fee: u128,
    tokens: HashMap<String, i128>,
    slot: u64,
}

impl Landed {
    /// Adds one landed transaction, read from its own balance record.
    pub(super) fn add(&mut self, proof: &Value, hash: &str, wallet: &str) -> Result<(), String> {
        let meta = &proof["meta"];
        if proof["transaction"]["signatures"][0] != hash || meta.get("err") != Some(&Value::Null) {
            return Err("An earlier Solana transaction is not available yet".into());
        }
        // The wallet pays for every transaction it signs, so it comes first.
        if proof["transaction"]["message"]["accountKeys"][0]["pubkey"] != wallet {
            return Err("An earlier Solana transaction has another payer".into());
        }
        let lamports = |field: &str| meta[field][0].as_u64().ok_or("Missing SOL balance");
        self.native += i128::from(lamports("postBalances")?) - i128::from(lamports("preBalances")?);
        self.fee += u128::from(meta["fee"].as_u64().ok_or("Missing Solana fee")?);
        self.slot = self.slot.max(proof["slot"].as_u64().ok_or("Missing slot")?);
        let mut owned = HashMap::<u64, (String, u64, u64)>::new();
        for (field, sign) in [("preTokenBalances", -1), ("postTokenBalances", 1)] {
            for entry in meta[field].as_array().ok_or("Missing token balances")? {
                if entry["owner"].as_str().ok_or("Missing token owner")? != wallet {
                    continue;
                }
                let units = entry["uiTokenAmount"]["amount"]
                    .as_str()
                    .and_then(|n| n.parse::<u64>().ok())
                    .ok_or("Invalid token balance")?;
                let mint = entry["mint"].as_str().ok_or("Missing token mint")?;
                *self.tokens.entry(mint.to_owned()).or_default() += sign * i128::from(units);
                let index = entry["accountIndex"]
                    .as_u64()
                    .ok_or("Missing token account")?;
                if sign < 0 {
                    owned.insert(index, (mint.to_owned(), units, 0));
                } else if let Some(account) = owned.get_mut(&index) {
                    account.2 = units;
                }
            }
        }
        for (index, (mint, before, after)) in owned {
            let held = |field: &str| {
                usize::try_from(index)
                    .ok()
                    .and_then(|index| meta[field][index].as_u64())
                    .ok_or("Missing SOL balance")
            };
            self.native += rent_change(
                &mint,
                (held("preBalances")?, before),
                (held("postBalances")?, after),
            );
        }
        Ok(())
    }

    /// SOL used beyond the reviewed input and the quoted router fee.
    fn cost(&self, transfer: &Transfer) -> u128 {
        u128::try_from(-self.native)
            .unwrap_or(0)
            .saturating_sub(transfer.native_cap())
            .max(self.fee)
    }
}

/// Checks the order's whole effect so far: what already landed plus the change
/// from `before` to `after`. Returns the SOL it costs beyond the reviewed input
/// and the quoted router fee. Only the `last` transaction owes the output.
pub(super) fn check_solana_accounts(
    transfer: &Transfer,
    landed: &Landed,
    keys: &[String],
    before: &[Value],
    after: &[Value],
    fee: u64,
    last: bool,
) -> Result<u128, String> {
    if before.len() != keys.len() || after.len() != keys.len() {
        return Err("The network returned an incomplete simulation".into());
    }
    let wallet = &transfer.sender;
    let mut lamports = None;
    let mut rent = 0;
    let mut tokens = landed.tokens.clone();
    for ((key, before), after) in keys.iter().zip(before).zip(after) {
        if key == wallet {
            if after["owner"] != "11111111111111111111111111111111" {
                return Err("This route would hand over your Solana account".into());
            }
            let read = |v: &Value| v["lamports"].as_u64().ok_or("Missing SOL balance");
            lamports = Some(i128::from(read(after)?) - i128::from(read(before)?));
            continue;
        }
        let (old, new) = (token_state(before)?, token_state(after)?);
        let owned_before = old.as_ref().filter(|a| &a.owner == wallet);
        let owned_after = new.as_ref().filter(|a| &a.owner == wallet);
        if let Some(old) = owned_before {
            if owned_after.is_none() && !after.is_null() {
                return Err("This route would hand over a token account".into());
            }
            if let Some(new) = owned_after
                && (new.mint != old.mint
                    || (new.delegate.is_some()
                        && (new.delegate != old.delegate || new.delegated > old.delegated))
                    || (new.close_authority.is_some()
                        && new.close_authority != old.close_authority))
            {
                return Err("This route would grant control of a token account".into());
            }
            let held = |account: &Value| account["lamports"].as_u64().unwrap_or(0);
            rent += rent_change(
                &old.mint,
                (held(before), old.amount),
                (held(after), owned_after.map_or(0, |new| new.amount)),
            );
        } else if owned_after.is_some_and(|a| a.delegate.is_some() || a.close_authority.is_some()) {
            return Err("This route would grant control of a token account".into());
        }
        // The wallet's signature may control this account, and its format is
        // not known here, so it may only gain SOL.
        if owned_before.is_none()
            && names_wallet(before, wallet)?
            && (after["owner"] != before["owner"]
                || after["data"] != before["data"]
                || after["lamports"].as_u64() < before["lamports"].as_u64())
        {
            return Err("This route would change another account your wallet controls".into());
        }
        for (state, sign) in [(owned_before, -1), (owned_after, 1)] {
            if let Some(state) = state {
                *tokens.entry(state.mint.clone()).or_default() += sign * i128::from(state.amount);
            }
        }
    }
    let lamports = lamports.ok_or("Your account is missing from the simulation")? + rent;
    for (mint, change) in &tokens {
        let lost = u128::try_from(-change).unwrap_or(0);
        if Some(mint) == transfer.token.as_ref() {
            if lost > transfer.amount {
                return Err("This route would spend more than the reviewed amount".into());
            }
        } else if lost > 0 {
            return Err("This route would move another token out of your wallet".into());
        }
    }
    let so_far = Landed {
        native: landed.native + lamports,
        fee: landed.fee + u128::from(fee),
        ..Default::default()
    };
    if last && let Some((_, minimum)) = &transfer.output {
        let gained = match output_token(transfer) {
            Some(mint) => tokens.get(mint).copied().unwrap_or(0),
            None => so_far.native + i128::try_from(so_far.fee).map_err(|_| "Invalid SOL fee")?,
        };
        if u128::try_from(gained).unwrap_or(0) < *minimum {
            return Err("This route would return less than the reviewed minimum".into());
        }
    }
    let cost = so_far.cost(transfer);
    if cost > MAX_SOLANA_COST {
        return Err("This route would spend more SOL than its quoted fees".into());
    }
    Ok(cost)
}

/// Enough of each account to see who controls it.
const ACCOUNT_BYTES: usize = 1024;

const REFUSED: &str = "This route fails when simulated. Nothing more was signed.";

/// Simulates Solana transactions in order, each on top of the ones before it.
/// The first `signed` of them are signed but not on chain yet. Returns the SOL
/// cost of the next transaction and of all unsigned ones.
pub(super) async fn solana(
    client: &(impl SolanaRpc + Sync),
    transfer: &Transfer,
    landed: &Landed,
    queue: &[(&VersionedTransaction, &str)],
    signed: usize,
) -> Result<(u128, u128), String> {
    if queue.len() > MAX_BUNDLE || signed >= queue.len() {
        return Err("This route has too many Solana transactions".into());
    }
    let mut keys: Vec<String> = vec![];
    let mut used: Vec<Vec<String>> = vec![];
    for (transaction, raw) in queue {
        let mut own = vec![];
        let lookups = crate::swap_solana::order_lookups(client, raw)
            .await
            .map_err(|error| error.replace("Jupiter", "GUM"))?;
        for key in crate::tx::swap_solana::resolved_keys(transaction, &lookups)? {
            let key = key.to_string();
            if !keys.contains(&key) {
                keys.push(key.clone());
            }
            own.push(key);
        }
        used.push(own);
    }
    let mut accounts = vec![];
    for chunk in keys.chunks(100) {
        let reply = client
            .swap_rpc(
                "getMultipleAccounts",
                json!([chunk, {"encoding":"base64","commitment":"confirmed",
                    "minContextSlot":landed.slot,"dataSlice":{"offset":0,"length":ACCOUNT_BYTES}}]),
            )
            .await?;
        accounts.extend(
            reply["value"]
                .as_array()
                .filter(|accounts| accounts.len() == chunk.len())
                .ok_or("Solana accounts are unavailable")?
                .iter()
                .cloned(),
        );
    }
    // Only accounts the wallet may control matter: its own, token accounts,
    // ones that name it, and ones that do not exist yet.
    let mut watched = vec![];
    for (key, account) in keys.into_iter().zip(accounts) {
        if key == transfer.sender
            || account.is_null()
            || account["owner"]
                .as_str()
                .is_some_and(|owner| TOKEN_PROGRAMS.contains(&owner))
            || names_wallet(&account, &transfer.sender)?
        {
            watched.push(key);
        }
    }
    let keys = watched;
    let (before, stages) = simulate_bundle(client, landed, queue, &keys, &used).await?;
    let mut fees = 0u64;
    let mut costs = vec![landed.cost(transfer)];
    for (index, (after, fee)) in stages.iter().enumerate() {
        fees = fees.checked_add(*fee).ok_or("Invalid Solana fee")?;
        let last = index + 1 == stages.len();
        costs.push(check_solana_accounts(
            transfer, landed, &keys, &before, after, fees, last,
        )?);
    }
    let base = costs[signed];
    let highest = costs[signed + 1..].iter().copied().max().unwrap_or(0);
    Ok((
        costs[signed + 1].saturating_sub(base),
        highest.saturating_sub(base),
    ))
}

type Stages = Vec<(Vec<Value>, u64)>;

/// Account states before the first transaction and after each one. The node
/// limits how many accounts it returns, so each transaction lists only its own
/// and every other account keeps its last state.
async fn simulate_bundle(
    client: &(impl SolanaRpc + Sync),
    landed: &Landed,
    queue: &[(&VersionedTransaction, &str)],
    keys: &[String],
    used: &[Vec<String>],
) -> Result<(Vec<Value>, Stages), String> {
    let own: Vec<Vec<usize>> = used
        .iter()
        .map(|used| {
            (0..keys.len())
                .filter(|index| used.contains(&keys[*index]))
                .collect()
        })
        .collect();
    let after: Vec<Value> = own
        .iter()
        .map(|own| {
            let addresses: Vec<&String> = own.iter().map(|index| &keys[*index]).collect();
            json!({"encoding":"base64","addresses":addresses})
        })
        .collect();
    let mut first = vec![Value::Null; queue.len()];
    first[0] = json!({"encoding":"base64","addresses":keys});
    let raw: Vec<&str> = queue.iter().map(|(_, raw)| *raw).collect();
    let result = client
        .swap_rpc(
            "simulateBundle",
            json!([{"encodedTransactions":raw},{"skipSigVerify":true,"replaceRecentBlockhash":false,
                "preExecutionAccountsConfigs":first,"postExecutionAccountsConfigs":after}]),
        )
        .await
        .map_err(|error| format!("Solana could not simulate this route: {error}"))?;
    if result["context"]["slot"]
        .as_u64()
        .is_none_or(|slot| slot < landed.slot)
    {
        return Err("Solana's simulation is behind the last transaction".into());
    }
    let value = &result["value"];
    let results = value["transactionResults"]
        .as_array()
        .filter(|results| results.len() == queue.len())
        .ok_or("The network returned an incomplete simulation")?;
    if value["summary"] != "succeeded" || results.iter().any(|r| r.get("err") != Some(&Value::Null))
    {
        return Err(REFUSED.into());
    }
    // The node reports a closed account as an empty one without SOL.
    let read = |value: &Value| -> Result<Vec<Value>, String> {
        let accounts = value
            .as_array()
            .ok_or("The network returned an incomplete simulation")?;
        Ok(accounts
            .iter()
            .map(|account| match account["lamports"].as_u64() {
                Some(0) => Value::Null,
                _ => account.clone(),
            })
            .collect())
    };
    let before = read(&results[0]["preExecutionAccounts"])?;
    let mut state = before.clone();
    let mut stages = vec![];
    for (result, own) in results.iter().zip(own) {
        let after = read(&result["postExecutionAccounts"])?;
        if after.len() != own.len() || state.len() != keys.len() {
            return Err("The network returned an incomplete simulation".into());
        }
        for (index, account) in own.into_iter().zip(after) {
            state[index] = account;
        }
        let fee = result["fee"].as_u64().ok_or("Solana fee is unavailable")?;
        stages.push((state.clone(), fee));
    }
    Ok((before, stages))
}

#[cfg(test)]
#[path = "../../tests/commands/gum/simulate.rs"]
mod tests;
