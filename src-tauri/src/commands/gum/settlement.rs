use super::{provider::Provider, *};
use crate::{
    operations::{TransactionAttempt, TransactionStatus, TransactionStep, reconcile_operation},
    providers::{
        self,
        http::{http_get_json, json_rpc_result, rpc_post, rpc_post_network},
    },
    swap_solana::SolanaRpc,
    tx::tx_status::{Execution, Finality, TxStatus},
};

async fn finalized(
    client: &reqwest::Client,
    network: &str,
    hash: &str,
) -> Result<TxStatus, String> {
    if hash.is_empty() || hash.len() > 128 || !hash.bytes().all(|b| b.is_ascii_alphanumeric()) {
        return Err("Invalid transaction identifier".into());
    }
    if let Some(config) = providers::evm::evm_config_by_id(network) {
        providers::evm::verify_evm_chain(client, config).await?;
    }
    providers::fetch_tx_observation(client, network, hash)
        .await?
        .filter(|s| s.execution == Execution::Succeeded && s.finality == Finality::Finalized)
        .ok_or_else(|| "Waiting for successful chain finality".into())
}

fn solana_credit(
    proof: &Value,
    hash: &str,
    slot: Option<u64>,
    owner: &str,
    token: &str,
) -> Result<u128, String> {
    let meta = &proof["meta"];
    if slot.is_none()
        || proof["slot"].as_u64() != slot
        || proof["transaction"]["signatures"][0] != hash
        || meta.get("err") != Some(&Value::Null)
    {
        return Err("Solana transaction identity changed".into());
    }
    if token == "native" {
        let keys = proof["transaction"]["message"]["accountKeys"]
            .as_array()
            .ok_or("Missing account keys")?;
        let i = keys
            .iter()
            .position(|key| key["pubkey"] == owner)
            .ok_or("Missing recipient")?;
        let balance = |field: &str| meta[field][i].as_u64().ok_or("Missing SOL balance");
        return Ok(u128::from(
            balance("postBalances")?.saturating_sub(balance("preBalances")?),
        ));
    }
    let total = |field: &str| -> Result<u128, String> {
        let mut indices = std::collections::HashSet::new();
        let mut amount = 0u128;
        for entry in meta[field].as_array().ok_or("Missing SPL balances")? {
            if entry["mint"] != token {
                continue;
            }
            if entry["owner"].as_str().ok_or("Missing SPL owner")? != owner {
                continue;
            }
            if !indices.insert(entry["accountIndex"].as_u64().ok_or("Missing SPL index")?) {
                return Err("Duplicate SPL balance".into());
            }
            let units = entry["uiTokenAmount"]["amount"]
                .as_str()
                .and_then(|n| n.parse::<u128>().ok())
                .ok_or("Invalid SPL amount")?;
            amount = amount.checked_add(units).ok_or("SPL amount overflow")?;
        }
        Ok(amount)
    };
    Ok(total("postTokenBalances")?.saturating_sub(total("preTokenBalances")?))
}

/// Net BTC credit: outputs to the owner minus the owner's own inputs, so
/// returned change is not counted as income.
fn bitcoin_credit(tx: &Value, owner: &str) -> Result<u128, String> {
    let sum = |outputs: Vec<&Value>| {
        outputs
            .into_iter()
            .filter(|output| output["scriptpubkey_address"] == owner)
            .try_fold(0u128, |total, output| {
                let value = output["value"].as_u64().ok_or("Invalid Bitcoin output")?;
                Ok::<_, String>(total + u128::from(value))
            })
    };
    let outputs = tx["vout"].as_array().ok_or("Missing Bitcoin outputs")?;
    let inputs = tx["vin"]
        .as_array()
        .ok_or("Missing Bitcoin inputs")?
        .iter()
        .map(|input| {
            let spent = &input["prevout"];
            if spent.is_object() {
                Ok(spent)
            } else {
                Err("Missing Bitcoin input details".to_string())
            }
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(sum(outputs.iter().collect())?.saturating_sub(sum(inputs)?))
}

const TRANSFER: &str = "ddf252ad1be2c89b69c2b068fc378daa952ba7f163c4a11628f55a4df523b3ef";

/// Net TRX or TRC-20 credit proved by a solidified transaction and its receipt.
pub(super) fn tron_credit(
    tx: &Value,
    info: &Value,
    hash: &str,
    owner: &str,
    token: &str,
) -> Result<u128, String> {
    if tx["txID"] != hash || info["id"] != hash {
        return Err("TRON transaction identity changed".into());
    }
    let owner = providers::tron::tron_address_to_hex(owner)?;
    let list = |value: &Value| value.as_array().cloned().unwrap_or_default();
    if token == "native" {
        let contract = &tx["raw_data"]["contract"][0];
        let transfer = &contract["parameter"]["value"];
        let (mut total, mut spent) = (0u128, 0u128);
        if contract["type"] == "TransferContract" {
            let amount = u128::from(transfer["amount"].as_u64().ok_or("Missing TRX amount")?);
            if transfer["to_address"] == owner {
                total += amount;
            }
            if transfer["owner_address"] == owner {
                spent += amount;
            }
        } else if transfer["owner_address"] == owner {
            // Nodes leave out a call value of zero.
            spent += u128::from(transfer["call_value"].as_u64().unwrap_or(0));
        }
        for inner in list(&info["internal_transactions"]) {
            let (to, from) = (
                inner["transferTo_address"] == owner,
                inner["caller_address"] == owner,
            );
            if inner["rejected"] == true {
                continue;
            }
            for value in list(&inner["callValueInfo"]) {
                // Entries with a token ID are TRC-10 assets.
                if value.get("tokenId").is_none() {
                    let amount = u128::from(value["callValue"].as_u64().unwrap_or(0));
                    total += if to { amount } else { 0 };
                    spent += if from { amount } else { 0 };
                }
            }
        }
        return Ok(total.saturating_sub(spent));
    }
    let token = providers::tron::tron_address_to_hex(token)?;
    let (mut received, mut spent) = (0u128, 0u128);
    for log in list(&info["log"]) {
        let topic = |index: usize| log["topics"][index].as_str().unwrap_or_default();
        if log["address"] != token[2..] || topic(0) != TRANSFER {
            continue;
        }
        let amount = log["data"]
            .as_str()
            .and_then(|data| u128::from_str_radix(data, 16).ok())
            .ok_or("Invalid TRC-20 amount")?;
        if topic(2).ends_with(&owner[2..]) {
            received = received
                .checked_add(amount)
                .ok_or("TRC-20 amount overflow")?;
        }
        if topic(1).ends_with(&owner[2..]) {
            spent = spent.checked_add(amount).ok_or("TRC-20 amount overflow")?;
        }
    }
    Ok(received.saturating_sub(spent))
}

fn hex_units(value: &Value) -> Result<u128, String> {
    value
        .as_str()
        .and_then(|s| s.strip_prefix("0x"))
        .and_then(|s| u128::from_str_radix(s, 16).ok())
        .ok_or_else(|| "Invalid native amount".into())
}

/// Value sent straight to the owner, when the payout is a plain transfer.
fn direct_credit(
    tx: &Value,
    hash: &str,
    block_hash: Option<&str>,
    owner: &str,
) -> Result<Option<u128>, String> {
    if !tx["hash"]
        .as_str()
        .is_some_and(|found| found.eq_ignore_ascii_case(hash))
        || block_hash.is_none()
        || tx["blockHash"].as_str() != block_hash
    {
        return Err("Payout transaction identity changed".into());
    }
    if tx["to"]
        .as_str()
        .is_some_and(|to| to.eq_ignore_ascii_case(owner))
    {
        // Paying yourself is not a payout.
        if tx["from"]
            .as_str()
            .is_none_or(|from| from.eq_ignore_ascii_case(owner))
        {
            return Ok(Some(0));
        }
        return hex_units(&tx["value"]).map(Some);
    }
    Ok(None)
}

/// Public endpoints that serve `debug_traceTransaction`. Most nodes do not.
fn trace_urls(network: &str) -> &'static [&'static str] {
    match network {
        "arbitrum_one" => &["https://arb-one.api.pocket.network"],
        "avalanche_c" => &[
            "https://avalanche.drpc.org",
            "https://avax.api.pocket.network",
        ],
        "base" => &["https://base.drpc.org", "https://base.api.pocket.network"],
        "bnb" => &["https://bsc.drpc.org", "https://bsc.api.pocket.network"],
        "ethereum" => &["https://eth.api.pocket.network", "https://eth.drpc.org"],
        "monad" => &["https://rpc.monad.xyz"],
        "optimism" => &["https://optimism.drpc.org", "https://op.api.pocket.network"],
        "polygon" => &[
            "https://polygon.drpc.org",
            "https://poly.api.pocket.network",
        ],
        _ => &[],
    }
}

/// Native coin a contract paid `owner`. Such payouts leave no log.
async fn trace(
    client: &reqwest::Client,
    network: &str,
    hash: &str,
    tx: &Value,
    owner: &str,
) -> Result<u128, String> {
    let body = json!({"jsonrpc":"2.0","id":1,"method":"debug_traceTransaction",
        "params":[hash,{"tracer":"callTracer"}]});
    for url in trace_urls(network) {
        if let Ok(reply) = rpc_post(client, url, &body).await
            && let Ok(trace) = json_rpc_result(&reply, "Trace")
            && let Ok(amount) = traced_credit(trace, tx, owner)
        {
            return Ok(amount);
        }
    }
    Err(
        "No network node can show this payout right now. Check the transaction in an explorer."
            .into(),
    )
}

/// Net native coin `owner` gained in a trace of the canonical transaction.
fn traced_credit(trace: &Value, tx: &Value, owner: &str) -> Result<u128, String> {
    let same = |a: &Value, b: &Value| match (a.as_str(), b.as_str()) {
        (Some(a), Some(b)) => a.eq_ignore_ascii_case(b),
        _ => false,
    };
    if !same(&trace["from"], &tx["from"])
        || !same(&trace["to"], &tx["to"])
        || !same(&trace["input"], &tx["input"])
        || hex_units(&trace["value"])? != hex_units(&tx["value"])?
        || trace.get("error").is_some()
    {
        return Err("The trace belongs to another transaction".into());
    }
    let is_owner = |side: &Value| side.as_str().is_some_and(|a| a.eq_ignore_ascii_case(owner));
    let (mut received, mut sent) = (0u128, 0u128);
    let mut open = vec![trace];
    while let Some(call) = open.pop() {
        // A reverted call undoes everything inside it.
        if call.get("error").is_some() {
            continue;
        }
        match call["type"].as_str() {
            Some("CALL" | "CREATE" | "CREATE2" | "SELFDESTRUCT") => {
                let value = hex_units(&call["value"])?;
                if is_owner(&call["to"]) {
                    received = received.checked_add(value).ok_or("Payout is too large")?;
                }
                if is_owner(&call["from"]) {
                    sent = sent.checked_add(value).ok_or("Payout is too large")?;
                }
            }
            // These repeat or omit a value without moving any coin.
            Some("DELEGATECALL" | "STATICCALL" | "CALLCODE") => {}
            _ => return Err("Unknown call in the payout trace".into()),
        }
        open.extend(call["calls"].as_array().into_iter().flatten());
    }
    Ok(received.saturating_sub(sent))
}

/// Traces come from another node. When the owner sent nothing in the block, its
/// balance must have grown by at least the traced amount. Pruned nodes return
/// nothing to compare.
fn check_balance(
    amount: u128,
    nonces: (Option<u128>, Option<u128>),
    balances: (Option<u128>, Option<u128>),
) -> Result<(), String> {
    if let ((Some(nonce), Some(next)), (Some(before), Some(after))) = (nonces, balances)
        && nonce == next
        && after.saturating_sub(before) < amount
    {
        return Err("The payout trace does not match the balance on chain".into());
    }
    Ok(())
}

/// A payout cannot be older than its order. Clocks differ a little between
/// chains, and Bitcoin block times can be more than an hour off.
fn check_age(network: &str, paid_ms: Option<i64>, ordered_ms: i64) -> Result<(), String> {
    let minutes = if network == "bitcoin" { 120 } else { 10 };
    if paid_ms.ok_or("The payout has no block time yet")? < ordered_ms - minutes * 60_000 {
        return Err("The reported payout is older than this order".into());
    }
    Ok(())
}

/// Whether another order was already verified with this payout.
fn claimed(operations: &[Operation], id: &str, chain: &str, payout: &str) -> bool {
    operations
        .iter()
        .filter_map(|operation| operation.gum.as_ref())
        .filter(|gum| gum.id != id)
        .filter_map(|gum| gum.verified.as_ref())
        .any(|proof| {
            ["destinationTx", "refundTx"]
                .iter()
                .filter_map(|field| proof[*field].as_str())
                .any(|known| same(chain, known, payout))
        })
}

/// Amount a finalized transaction credited to `owner`, from chain data alone.
async fn credit(
    client: &reqwest::Client,
    network: &str,
    hash: &str,
    owner: &str,
    token: &str,
    minimum: u128,
    ordered_ms: i64,
) -> Result<u128, String> {
    if minimum == 0 {
        return Err("Missing expected payout".into());
    }
    let observation = finalized(client, network, hash).await?;
    let config = network_by_id(network).ok_or("Unknown settlement chain")?;
    let amount = match network {
        "solana" => {
            let proof = client
                .swap_rpc(
                    "getTransaction",
                    json!([hash,{"encoding":"jsonParsed","commitment":"finalized","maxSupportedTransactionVersion":0}]),
                )
                .await?;
            let paid = proof["blockTime"].as_i64().map(|seconds| seconds * 1000);
            check_age(network, paid, ordered_ms)?;
            solana_credit(&proof, hash, observation.slot, owner, token)?
        }
        "bitcoin" if token == "native" => {
            let tx = http_get_json(client, &format!("{}/tx/{hash}", config.api_url()?)).await?;
            if tx["txid"] != hash
                || observation.block_hash.is_none()
                || tx["status"]["block_hash"].as_str() != observation.block_hash.as_deref()
            {
                return Err("Bitcoin inclusion changed".into());
            }
            let paid = tx["status"]["block_time"].as_i64();
            check_age(network, paid.map(|seconds| seconds * 1000), ordered_ms)?;
            bitcoin_credit(&tx, owner)?
        }
        "tron" => {
            let read = |method: &str| {
                format!(
                    "{}/walletsolidity/{method}",
                    config.rpc_url().unwrap_or_default()
                )
            };
            let body = json!({"value":hash});
            let tx = rpc_post(client, &read("gettransactionbyid"), &body).await?;
            let info = rpc_post(client, &read("gettransactioninfobyid"), &body).await?;
            check_age(network, info["blockTimeStamp"].as_i64(), ordered_ms)?;
            tron_credit(&tx, &info, hash, owner, token)?
        }
        _ if config.kind == "evm" => {
            let call = async |method: &str, params: Value| -> Result<Value, String> {
                let body = json!({"jsonrpc":"2.0","id":1,"method":method,"params":params});
                let reply = rpc_post_network(client, network, config.rpc_url()?, &body).await?;
                Ok(json_rpc_result(&reply, method)?.clone())
            };
            let block = call(
                "eth_getBlockByHash",
                json!([observation.block_hash.as_deref(), false]),
            )
            .await?;
            let paid = hex_units(&block["timestamp"])
                .ok()
                .and_then(|seconds| i64::try_from(seconds).ok()?.checked_mul(1000));
            check_age(network, paid, ordered_ms)?;
            if token != "native" {
                let receipt = call("eth_getTransactionReceipt", json!([hash])).await?;
                return providers::relay::verify_token_credit(
                    owner,
                    token,
                    minimum,
                    hash,
                    &observation,
                    &receipt,
                );
            }
            let tx = call("eth_getTransactionByHash", json!([hash])).await?;
            match direct_credit(&tx, hash, observation.block_hash.as_deref(), owner)? {
                Some(amount) => amount,
                None => {
                    let height = observation
                        .block_height
                        .filter(|height| *height > 0)
                        .ok_or("Missing payout block")?;
                    let amount = trace(client, network, hash, &tx, owner).await?;
                    let read = async |method: &str, height: u64| -> Option<u128> {
                        let params = json!([owner, format!("0x{height:x}")]);
                        hex_units(&call(method, params).await.ok()?).ok()
                    };
                    let count = "eth_getTransactionCount";
                    check_balance(
                        amount,
                        (read(count, height - 1).await, read(count, height).await),
                        (
                            read("eth_getBalance", height - 1).await,
                            read("eth_getBalance", height).await,
                        ),
                    )?;
                    amount
                }
            }
        }
        _ => return Err("Payout evidence unavailable for this asset".into()),
    };
    if amount < minimum {
        return Err("The payout on chain is below the agreed minimum".into());
    }
    Ok(amount)
}

/// Proof that an unseen transaction can no longer land: its lifetime ended on
/// the finalized chain, and a lookup after that still finds nothing.
async fn lapsed(
    client: &reqwest::Client,
    network: &str,
    attempt: &TransactionAttempt,
) -> Result<bool, String> {
    let age = chrono::DateTime::parse_from_rfc3339(&attempt.updated_at)
        .map(|at| now() - at.timestamp_millis())
        .unwrap_or(0);
    let ended = match network {
        // A fresh blockhash may not be finalized yet, so wait out its lifetime.
        "solana" if age > 300_000 => {
            let hash = attempt
                .nonce_or_sequence
                .as_deref()
                .ok_or("Missing blockhash")?;
            client
                .swap_rpc("isBlockhashValid", json!([hash,{"commitment":"finalized"}]))
                .await?["value"]
                == false
        }
        "tron" => {
            let raw: Value = serde_json::from_str(attempt.raw_tx.as_deref().unwrap_or_default())
                .map_err(|_| "Invalid saved TRON transaction")?;
            let expiration = raw["raw_data"]["expiration"]
                .as_u64()
                .ok_or("Missing TRON expiry")?;
            let config = network_by_id(network).ok_or("Unknown source network")?;
            let url = format!("{}/walletsolidity/getnowblock", config.rpc_url()?);
            rpc_post(client, &url, &json!({})).await?["block_header"]["raw_data"]["timestamp"]
                .as_u64()
                .ok_or("Missing TRON block time")?
                > expiration
        }
        _ => false,
    };
    Ok(ended
        && providers::fetch_tx_observation(client, network, &attempt.tx_hash)
            .await?
            .is_none())
}

fn finished(attempt: &TransactionAttempt) -> bool {
    attempt
        .tx_status
        .as_ref()
        .is_some_and(|status| status.finality == Finality::Finalized)
}

fn dead(attempt: &TransactionAttempt) -> bool {
    attempt.status == TransactionStatus::Failed
        && (finished(attempt) || attempt.tx_status.is_none())
}

/// No signed transaction can still move the funds, and none did.
fn unfunded(operation: &Operation) -> bool {
    operation.attempts.iter().all(|attempt| {
        dead(attempt) || (attempt.step != TransactionStep::Send && finished(attempt))
    })
}

/// Whether the person can continue signing, or resend a saved signature report.
fn resumable(operation: &Operation, order: &Value) -> bool {
    let Some(funding) = operation.gum.as_ref() else {
        return false;
    };
    let funded = operation
        .attempts
        .iter()
        .any(|attempt| attempt.step == TransactionStep::Send);
    !is_manual(&funding.order)
        && matches!(
            order["status"].as_str(),
            Some("awaiting_signature" | "executing")
        )
        && !operation.attempts.iter().any(dead)
        && (funded || fresh(order))
        && order["steps"].as_array().is_some_and(|steps| {
            steps.iter().enumerate().any(|(index, step)| {
                step["status"] == "pending"
                    && !funding
                        .records
                        .iter()
                        .any(|record| record.n == index as u64 + 1 && record.broadcast())
            })
        })
}

fn save(
    state: &Mutex<AppState>,
    generation: u64,
    before: &Operation,
    after: &Operation,
) -> Result<(), String> {
    let mut guard = state.lock().map_err(|_| "Wallet unavailable")?;
    crate::cctp_execution::save_operation(&mut guard, generation, before, after)
}

/// Follows an order without signing or submitting anything.
pub(super) async fn status(
    state: State<'_, Mutex<AppState>>,
    clients: State<'_, ProviderClients>,
    id: String,
) -> Result<Value, String> {
    let client = clients.http();
    let (generation, mut snapshot) = saved(&state, &id)?;
    let funding = snapshot.gum.clone().ok_or("Missing order")?;
    if let Some(proof) = funding.verified {
        return Ok(proof);
    }
    let network = snapshot.source_asset.network.clone();
    let mut next = snapshot.clone();
    reconcile_operation(&mut next, &clients).await?;
    for attempt in &mut next.attempts {
        if attempt.tx_status.is_none()
            && attempt.status != TransactionStatus::Failed
            && lapsed(client, &network, attempt).await.unwrap_or(false)
        {
            attempt.status = TransactionStatus::Failed;
            attempt.error = Some("Expired before it reached the chain".into());
        }
    }
    let evidence = |operation: &Operation| {
        operation
            .attempts
            .iter()
            .map(|attempt| (attempt.status, attempt.tx_status.clone()))
            .collect::<Vec<_>>()
    };
    if evidence(&next) != evidence(&snapshot) {
        save(&state, generation, &snapshot, &next)?;
        snapshot = next;
    }

    let live = provider::Live(client);
    let mut result = live.order(&id).await?;
    engine::same_order(&funding.order, &result)?;
    // Only transaction IDs are reported here. Signatures wait for the person to
    // continue, because GUM submits those.
    let unreported = funding.records.iter().position(|record| {
        record.broadcast()
            && !record.reported
            && snapshot.attempts.iter().any(|attempt| {
                attempt.tx_hash == record.tx_hash
                    && attempt
                        .tx_status
                        .as_ref()
                        .is_some_and(|status| status.execution == Execution::Succeeded)
            })
    });
    if let Some(index) = unreported {
        let record = &funding.records[index];
        check_generation_id(&state, generation)?;
        result = live.report(&id, record.n, &record.body).await?;
        let mut next = snapshot.clone();
        next.gum.as_mut().ok_or("Missing order")?.records[index].reported = true;
        save(&state, generation, &snapshot, &next)?;
        snapshot = next;
    }

    let proof = match result["status"].as_str() {
        Some("failed" | "expired") if unfunded(&snapshot) => {
            json!({"id":id,"status":result["status"],"detail":"No funds were sent.","verified":true})
        }
        Some(outcome @ ("delivered" | "refunded")) => {
            let operations = {
                let guard = state.lock().map_err(|_| "Wallet unavailable")?;
                let wallet = guard.wallet.as_ref().ok_or("Wallet closed")?;
                wallet.operations.clone()
            };
            match settled(
                client,
                &operations,
                &snapshot,
                &funding,
                &result,
                outcome == "refunded",
            )
            .await
            {
                Ok(proof) => proof,
                Err(reason) => {
                    result["verification"] = json!(reason);
                    return Ok(result);
                }
            }
        }
        _ => {
            result["resumable"] = json!(resumable(&snapshot, &result));
            return Ok(result);
        }
    };
    let mut next = snapshot.clone();
    next.gum.as_mut().ok_or("Missing order")?.verified = Some(proof.clone());
    save(&state, generation, &snapshot, &next)?;
    Ok(proof)
}

/// Checks the source transaction and the payout on their own chains.
async fn settled(
    client: &reqwest::Client,
    operations: &[Operation],
    operation: &Operation,
    funding: &Funding,
    result: &Value,
    refund: bool,
) -> Result<Value, String> {
    let order = &funding.order;
    let chain = order["from"]["chain"].as_str().unwrap_or_default();
    let reported = result["sourceTx"]
        .as_str()
        .ok_or("Waiting for the source transaction")?;
    let source = operation
        .attempts
        .iter()
        .find(|attempt| {
            attempt.step == TransactionStep::Send && same(chain, &attempt.tx_hash, reported)
        })
        .ok_or("Waiting for the matching source transaction")?;
    finalized(client, &operation.source_asset.network, &source.tx_hash).await?;
    let recipient = order["recipient"].as_str().ok_or("Missing recipient")?;
    // A refund may arrive net of router fees, so any credit counts and its
    // amount is shown. A delivery must reach the reviewed minimum.
    let (network, field, owner, side, minimum) = if refund {
        let network = &operation.source_asset.network;
        (network, "refundTx", operation.sender.as_str(), "from", 1)
    } else {
        let minimum = units(order["minAmountOut"].as_str().unwrap_or_default())?;
        (
            &funding.destination,
            "destinationTx",
            recipient,
            "to",
            minimum,
        )
    };
    let payout = result[field]
        .as_str()
        .ok_or("Waiting for the payout transaction")?;
    let token = order[side]["token"]
        .as_str()
        .ok_or("Missing payout asset")?;
    let paid_chain = order[side]["chain"].as_str().unwrap_or_default();
    if claimed(operations, &funding.id, paid_chain, payout) {
        return Err("Another order already used the reported payout".into());
    }
    let ordered = chrono::DateTime::parse_from_rfc3339(&operation.created_at)
        .map_err(|_| "Invalid order time")?
        .timestamp_millis();
    let amount = credit(client, network, payout, owner, token, minimum, ordered).await?;
    let refunded = refund.then(|| {
        json!({
            "amount": amount.to_string(),
            "decimals": order["from"]["decimals"],
            "symbol": operation.symbol,
        })
    });
    Ok(json!({
        "id": funding.id,
        "status": result["status"],
        "sourceTx": source.tx_hash,
        "destinationTx": result["destinationTx"],
        "refundTx": result["refundTx"],
        "refunded": refunded,
        "verified": true,
    }))
}

fn check_generation_id(state: &Mutex<AppState>, generation: u64) -> Result<(), String> {
    if !state
        .lock()
        .map_err(|_| "Wallet unavailable")?
        .can_commit_refresh(generation)
    {
        return Err("Wallet changed".into());
    }
    Ok(())
}

#[cfg(test)]
#[path = "../../tests/commands/gum/settlement.rs"]
mod tests;
