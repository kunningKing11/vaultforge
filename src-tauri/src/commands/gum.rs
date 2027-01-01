use crate::{
    commands::tx,
    derivation::BitcoinAccount,
    dto::{TransferFeePreview, WalletSession},
    operations::Operation,
    providers::{
        bitcoin::{BITCOIN_SCAN_MAX_INDEX, BitcoinAccountSnapshot, BitcoinPreviewCache},
        http::ProviderClients,
    },
    registry::network_by_id,
    state::AppState,
    utxo::UtxoOrder,
};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};
use tauri::State;

use self::provider::Provider;

mod engine;
mod plan;
mod provider;
mod settlement;
mod simulate;

/// A GUM order saved with the operation that funds it.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub(crate) struct Funding {
    pub(crate) id: String,
    destination: String,
    /// The order exactly as reviewed, including its highest network fee.
    order: Value,
    verified: Option<Value>,
    /// Router fee in the source chain's coin.
    #[serde(default = "zero")]
    native_fee: String,
    /// Network fees already authorized, in base units.
    #[serde(default = "zero")]
    spent: String,
    #[serde(default)]
    records: Vec<Record>,
}

impl Funding {
    /// The order closed without moving the funds.
    pub(crate) fn unsent(&self) -> bool {
        self.verified
            .as_ref()
            .is_some_and(|proof| matches!(proof["status"].as_str(), Some("failed" | "expired")))
    }
}

fn zero() -> String {
    "0".into()
}

/// One signed step and the exact report GUM receives for it.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
struct Record {
    n: u64,
    tx_hash: String,
    body: Value,
    reported: bool,
}

impl Record {
    /// The wallet broadcast this step itself; the report carries only its ID.
    fn broadcast(&self) -> bool {
        self.body.get("txHash").is_some()
    }
    /// A Solana step signed for GUM to submit together with the others.
    fn returned(&self) -> bool {
        self.body.get("signed").is_some()
    }
}

fn units(value: &str) -> Result<u128, String> {
    value.parse().map_err(|_| "Invalid GUM amount".into())
}

const API: &str = "https://bridge-api.gum.ag/api/bridge/v2";

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Endpoint {
    chain: String,
    token: String,
}

#[derive(Clone)]
struct Offer {
    generation: u64,
    network: String,
    destination: String,
    symbol: String,
    token: Option<String>,
    sender: String,
    recipient: String,
    quote: Value,
}
#[derive(Default)]
pub(crate) struct GumState {
    offers: Mutex<Vec<Offer>>,
    ready: Mutex<std::collections::HashMap<String, (Offer, Value)>>,
}

fn same(chain: &str, a: &str, b: &str) -> bool {
    if chain.starts_with("evm:") {
        a.eq_ignore_ascii_case(b)
    } else {
        a == b
    }
}
fn matches_endpoint(actual: &Value, expected: &Endpoint) -> bool {
    actual["chain"] == expected.chain
        && actual["token"]
            .as_str()
            .is_some_and(|s| same(&expected.chain, s, &expected.token))
}
fn endpoint(
    state: &AppState,
    network: &str,
    endpoint: &Endpoint,
) -> Result<(String, String, u32), String> {
    let wallet = state
        .wallet
        .as_ref()
        .filter(|_| !state.locked)
        .ok_or("Unlock your wallet")?;
    let config = network_by_id(network).ok_or("Unknown network")?;
    let chain = match network {
        "bitcoin" | "solana" | "tron" => format!("{network}:mainnet"),
        _ if config.kind == "evm" => format!("evm:{}", config.chain_id()?),
        _ => return Err("Unsupported GUM network".into()),
    };
    let asset = wallet
        .assets
        .iter()
        .find(|a| {
            a.network == network
                && endpoint.chain == chain
                && same(
                    &chain,
                    a.token_address.as_deref().unwrap_or("native"),
                    &endpoint.token,
                )
        })
        .ok_or("Unknown wallet asset")?;
    let address = wallet
        .addresses
        .get(&config.address_key)
        .ok_or("Missing network address")?;
    Ok((address.clone(), asset.symbol.clone(), asset.decimals))
}
fn now() -> i64 {
    Utc::now().timestamp_millis()
}
fn fresh(value: &Value) -> bool {
    value["expiresAt"]
        .as_i64()
        .is_some_and(|expiry| expiry > now() + 5000)
}
async fn response(request: reqwest::RequestBuilder) -> Result<Value, String> {
    let result = request.send().await.map_err(|_| "GUM connection failed")?;
    if result.status().as_u16() == 429 {
        let delay = result
            .headers()
            .get("retry-after")
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.parse::<u64>().ok())
            .unwrap_or(5);
        return Err(format!("Retry after {delay}"));
    }
    let ok = result.status().is_success();
    let data: Value = result.json().await.map_err(|_| "Invalid GUM response")?;
    if !ok {
        return Err(data["error"]
            .as_str()
            .unwrap_or("GUM request failed")
            .to_owned());
    }
    Ok(data)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Request {
    from: Endpoint,
    to: Endpoint,
    network: String,
    destination: String,
    amount: String,
    slippage_bps: u16,
}

#[tauri::command]
pub(crate) async fn gum_routes(
    state: State<'_, Mutex<AppState>>,
    clients: State<'_, ProviderClients>,
    gum: State<'_, GumState>,
    request: Request,
) -> Result<Vec<Value>, String> {
    let Request {
        from,
        to,
        network,
        destination,
        amount,
        slippage_bps,
    } = request;
    if amount.parse::<u128>().unwrap_or_default() == 0 || !(1..=3000).contains(&slippage_bps) {
        return Err("Check amount and slippage".into());
    }
    let (generation, (sender, symbol, decimals), (recipient, _, out_decimals)) = {
        let state = state.lock().map_err(|_| "Wallet unavailable")?;
        (
            state.wallet_generation,
            endpoint(&state, &network, &from)?,
            endpoint(&state, &destination, &to)?,
        )
    };
    // GUM builds its own Bitcoin transactions from one address, so quote those
    // from the earliest address that can pay alone. Deposits use every address.
    let single = if network == "bitcoin" {
        let sats = amount.parse().map_err(|_| "BTC amount is too large")?;
        let (account, cache) = bitcoin_outputs(&state, generation)?;
        cache.single_sender(clients.http(), &account, sats).await?
    } else {
        Some(sender.clone())
    };
    let body = json!({"from":from,"to":to,"amount":amount,"slippageBps":slippage_bps,"sender":sender,"recipient":recipient,"recipientConnected":true});
    let mut manual = body.clone();
    manual["manual"] = json!(true);
    let url = format!("{API}/quotes");
    let (deposits, standard) =
        futures_util::join!(response(clients.http().post(&url).json(&manual)), async {
            let single = single
                .as_ref()
                .ok_or("No single Bitcoin address holds enough for this route")?;
            let mut body = body.clone();
            body["sender"] = json!(single);
            response(clients.http().post(&url).json(&body)).await
        });
    if let (Err(_), Err(error)) = (&deposits, &standard) {
        return Err(error.clone());
    }
    let mut output = vec![];
    let mut offers = gum.offers.lock().map_err(|_| "Quotes unavailable")?;
    offers.retain(|entry| entry.generation == generation && fresh(&entry.quote));
    for (deposit_mode, result) in [(true, deposits), (false, standard)] {
        let Ok(data) = result else { continue };
        for quote in data["quotes"].as_array().into_iter().flatten() {
            if !fresh(quote)
                || !matches_endpoint(&quote["from"], &from)
                || !matches_endpoint(&quote["to"], &to)
                || quote["from"]["decimals"] != decimals
                || quote["to"]["decimals"] != out_decimals
                || quote["amountIn"] != amount
                || quote["slippageBps"]
                    .as_u64()
                    .is_none_or(|bps| bps > u64::from(slippage_bps))
            {
                continue;
            }
            let mut item = quote.clone();
            item["depositMode"] = json!(deposit_mode);
            {
                if quote["id"].as_str().is_none_or(str::is_empty) {
                    continue;
                }
                offers.push(Offer {
                    generation,
                    network: network.clone(),
                    destination: destination.clone(),
                    symbol: symbol.clone(),
                    token: (from.token != "native").then(|| from.token.clone()),
                    sender: single
                        .as_ref()
                        .filter(|_| !deposit_mode)
                        .unwrap_or(&sender)
                        .clone(),
                    recipient: recipient.clone(),
                    quote: quote.clone(),
                });
            }
            output.push(item);
        }
    }
    Ok(output)
}

fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b))
}

fn validate_order(offer: &Offer, order: &Value) -> Result<(), String> {
    let q = &offer.quote;
    let minimum = |value: &Value| {
        value["minAmountOut"]
            .as_str()
            .and_then(|s| s.parse::<u128>().ok())
            .filter(|n| *n > 0)
            .ok_or("Invalid minimum")
    };
    let source = q["from"]["chain"].as_str().ok_or("Missing source chain")?;
    let dest = q["to"]["chain"]
        .as_str()
        .ok_or("Missing destination chain")?;
    if !fresh(order)
        || !order["id"].as_str().is_some_and(valid_id)
        || order["status"] != "awaiting_signature"
        || order["quoteId"] != q["id"]
        || order["route"]["name"] != q["route"]["name"]
        || order["amountIn"] != q["amountIn"]
        || minimum(order)? < minimum(q)?
        || !same(
            source,
            order["sender"].as_str().unwrap_or_default(),
            &offer.sender,
        )
        || !same(
            dest,
            order["recipient"].as_str().unwrap_or_default(),
            &offer.recipient,
        )
        || order["steps"]
            .as_array()
            .is_none_or(|steps| steps.iter().any(|step| step["status"] != "pending"))
    {
        return Err("GUM order differs from reviewed quote or has expired".into());
    }
    for side in ["from", "to"] {
        for key in ["chain", "token", "decimals"] {
            if order[side][key] != q[side][key] {
                return Err("GUM asset changed".into());
            }
        }
    }
    if is_manual(order)
        && order["steps"][0]["deadline"]
            .as_i64()
            .is_none_or(|deadline| deadline <= now() + 5000)
    {
        return Err("GUM's deposit window has closed".into());
    }
    Ok(())
}

fn is_manual(order: &Value) -> bool {
    order["steps"][0]["kind"] == "manual"
}

/// Binds an order to this wallet's accounts and to everything it may move.
fn transfer(
    wallet: &crate::dto::Wallet,
    network: &str,
    destination: &str,
    order: &Value,
    native_fee: u128,
) -> Result<plan::Transfer, String> {
    let address = |network: &str| {
        network_by_id(network)
            .and_then(|config| wallet.addresses.get(&config.address_key))
            .cloned()
            .ok_or("Missing network address")
    };
    let chain = |side: &str| order[side]["chain"].as_str().unwrap_or_default();
    let token = |side: &str| -> Result<Option<String>, String> {
        let token = order[side]["token"].as_str().ok_or("Missing order asset")?;
        Ok((token != "native").then(|| token.to_owned()))
    };
    let (mut sender, recipient) = (address(network)?, address(destination)?);
    let quoted = order["sender"].as_str().unwrap_or_default();
    if network == "bitcoin" && quoted != sender {
        // Any address of this wallet may pay, so prove that it is one.
        let account = BitcoinAccount::from_mnemonic(&wallet.mnemonic, &wallet.bip39_passphrase)?;
        sender = account
            .find_address(quoted, BITCOIN_SCAN_MAX_INDEX)?
            .address;
    }
    if !same(
        chain("from"),
        order["sender"].as_str().unwrap_or_default(),
        &sender,
    ) || !same(
        chain("to"),
        order["recipient"].as_str().unwrap_or_default(),
        &recipient,
    ) {
        return Err("This GUM order belongs to another wallet".into());
    }
    let amount = |field: &str| units(order[field].as_str().unwrap_or_default());
    Ok(plan::Transfer {
        network: network.to_owned(),
        token: token("from")?,
        decimals: order["from"]["decimals"]
            .as_u64()
            .and_then(|n| u8::try_from(n).ok())
            .ok_or("Invalid order decimals")?,
        amount: amount("amountIn")?,
        native_fee,
        output: if network == destination {
            Some((token("to")?, amount("minAmountOut")?))
        } else {
            None
        },
        held: wallet
            .assets
            .iter()
            .filter(|asset| asset.network == network)
            .filter_map(|asset| asset.token_address.clone())
            .collect(),
        sender,
    })
}

/// The quoted router fee, when it is charged in the source chain's own coin.
fn quoted_native_fee(offer: &Offer) -> u128 {
    let fee = &offer.quote["additionalSourceFee"];
    network_by_id(&offer.network)
        .filter(|config| {
            offer.token.is_some()
                && fee["symbol"] == config.native_asset.symbol
                && fee["decimals"] == config.native_asset.decimals
        })
        .and_then(|_| fee["amount"].as_str()?.parse().ok())
        .unwrap_or(0)
}

fn check_generation(state: &Mutex<AppState>, offer: &Offer) -> Result<(), String> {
    if !state
        .lock()
        .map_err(|_| "Wallet unavailable")?
        .can_commit_refresh(offer.generation)
    {
        return Err("Wallet changed".into());
    }
    Ok(())
}

#[tauri::command]
pub(crate) async fn gum_order(
    state: State<'_, Mutex<AppState>>,
    clients: State<'_, ProviderClients>,
    gum: State<'_, GumState>,
    quote_id: String,
) -> Result<Value, String> {
    let offer = {
        let mut offers = gum.offers.lock().map_err(|_| "Quotes unavailable")?;
        let index = offers
            .iter()
            .position(|o| o.quote["id"] == quote_id && fresh(&o.quote))
            .ok_or("Refresh GUM quotes")?;
        offers.remove(index)
    };
    check_generation(&state, &offer)?;
    let mut order = response(
        clients
            .http()
            .post(format!("{API}/orders"))
            .json(&json!({"quoteId":quote_id})),
    )
    .await?;
    validate_order(&offer, &order)?;
    let transfer = with_wallet(&state, &offer, |wallet| {
        transfer(
            wallet,
            &offer.network,
            &offer.destination,
            &order,
            quoted_native_fee(&offer),
        )
    })?;
    let steps = plan::check(&transfer, &order)?;
    let fee = if is_manual(&order) {
        manual_fee(&state, &clients, &offer, &order).await?
    } else {
        let native = &network_by_id(&offer.network)
            .ok_or("Unknown source network")?
            .native_asset;
        let preflight = provider::Live(clients.http())
            .preflight(&transfer, &[], &steps.iter().collect::<Vec<_>>())
            .await?;
        order["deferred"] = json!(preflight.deferred);
        TransferFeePreview {
            fee_amount: preflight.total.to_string(),
            fee_symbol: native.symbol.clone(),
            decimals: native.decimals,
        }
    };
    check_generation(&state, &offer)?;
    order["networkFee"] = json!(fee);
    order["quotedSlippageBps"] = offer.quote["slippageBps"].clone();
    order["quotedFeeUsd"] = offer.quote["feeUsd"].clone();
    order["routeFee"] = offer.quote["additionalSourceFee"].clone();
    let id = order["id"].as_str().ok_or("Invalid GUM order ID")?;
    let mut ready = gum.ready.lock().map_err(|_| "Orders unavailable")?;
    ready.retain(|_, (_, entry)| fresh(entry));
    ready.insert(id.to_owned(), (offer, order.clone()));
    Ok(order)
}

fn with_wallet<T>(
    state: &Mutex<AppState>,
    offer: &Offer,
    read: impl FnOnce(&crate::dto::Wallet) -> Result<T, String>,
) -> Result<T, String> {
    let state = state.lock().map_err(|_| "Wallet unavailable")?;
    if !state.can_commit_refresh(offer.generation) {
        return Err("Wallet changed".into());
    }
    read(state.wallet.as_ref().ok_or("Wallet closed")?)
}

/// The Bitcoin account with any outputs cached by the last refresh.
fn bitcoin_outputs(
    state: &Mutex<AppState>,
    generation: u64,
) -> Result<(BitcoinAccountSnapshot, Arc<BitcoinPreviewCache>), String> {
    let state = state.lock().map_err(|_| "Wallet unavailable")?;
    if !state.can_commit_refresh(generation) {
        return Err("Wallet changed".into());
    }
    let account = state
        .bitcoin_account
        .clone()
        .ok_or("Bitcoin account discovery is unavailable")?;
    Ok((account, state.bitcoin_preview.clone()))
}

async fn manual_fee(
    state: &State<'_, Mutex<AppState>>,
    clients: &State<'_, ProviderClients>,
    offer: &Offer,
    order: &Value,
) -> Result<TransferFeePreview, String> {
    let amount = order["amountIn"]
        .as_str()
        .ok_or("Invalid amount")?
        .to_owned();
    if offer.network == "bitcoin" {
        let (account, cache) = bitcoin_outputs(state, offer.generation)?;
        let sats = amount.parse().map_err(|_| "BTC amount is too large")?;
        let fee = cache.deposit_fee(clients.http(), &account, sats).await?;
        return Ok(TransferFeePreview {
            fee_amount: fee.to_string(),
            fee_symbol: "BTC".into(),
            decimals: 8,
        });
    }
    tx::preview_transfer_fee(
        state.clone(),
        clients.clone(),
        order["deposit"]["address"]
            .as_str()
            .ok_or("Missing deposit")?
            .to_owned(),
        offer.network.clone(),
        offer.token.clone(),
        amount,
    )
    .await
}

async fn read_order(client: &reqwest::Client, id: &str) -> Result<Value, String> {
    if !valid_id(id) {
        return Err("Invalid order ID".into());
    }
    let data = response(client.get(format!("{API}/orders/{id}"))).await?;
    if data["id"] != id {
        return Err("Unexpected order ID".into());
    }
    Ok(data)
}

/// Signs a reviewed order, or continues a saved one from its next step.
#[tauri::command]
pub(crate) async fn gum_execute(
    state: State<'_, Mutex<AppState>>,
    clients: State<'_, ProviderClients>,
    gum: State<'_, GumState>,
    id: String,
) -> Result<WalletSession, String> {
    let ready = gum
        .ready
        .lock()
        .map_err(|_| "Orders unavailable")?
        .remove(&id);
    let live = provider::Live(clients.http());
    let Some((offer, order)) = ready else {
        let (generation, operation) = saved(&state, &id)?;
        if operation
            .gum
            .as_ref()
            .is_none_or(|gum| gum.verified.is_some() || is_manual(&gum.order))
        {
            return Err("This order has no steps left to sign".into());
        }
        return engine::run(state.inner(), &live, generation, operation, true).await;
    };
    check_generation(&state, &offer)?;
    let funding = Funding {
        id: id.clone(),
        destination: offer.destination.clone(),
        order: order.clone(),
        verified: None,
        native_fee: quoted_native_fee(&offer).to_string(),
        spent: zero(),
        records: vec![],
    };
    if is_manual(&order) {
        return fund_manually(state, clients, offer, order, funding).await;
    }
    let mut operation = crate::operations::create_send_operation(
        crate::dto::AssetIdentity::new(&offer.network, offer.token.as_deref()),
        offer.sender.clone(),
        order["deposit"]["address"]
            .as_str()
            .unwrap_or(&offer.recipient)
            .to_owned(),
        units(order["amountIn"].as_str().unwrap_or_default())?,
        offer.symbol.clone(),
        format!("GUM {id}"),
    );
    operation.gum = Some(funding);
    engine::run(state.inner(), &live, offer.generation, operation, false).await
}

fn saved(state: &Mutex<AppState>, id: &str) -> Result<(u64, Operation), String> {
    let state = state.lock().map_err(|_| "Wallet unavailable")?;
    let wallet = state
        .wallet
        .as_ref()
        .filter(|_| !state.locked)
        .ok_or("Unlock your wallet")?;
    let operation = wallet
        .operations
        .iter()
        .find(|op| op.gum.as_ref().is_some_and(|g| g.id == id))
        .ok_or("Order already used or expired")?;
    Ok((state.wallet_generation, operation.clone()))
}

/// Sends the reviewed amount to the deposit address as an ordinary transfer.
async fn fund_manually(
    state: State<'_, Mutex<AppState>>,
    clients: State<'_, ProviderClients>,
    offer: Offer,
    order: Value,
    funding: Funding,
) -> Result<WalletSession, String> {
    let live = read_order(clients.http(), &funding.id).await?;
    validate_order(&offer, &live)?;
    if live["steps"] != order["steps"]
        || live["deposit"] != order["deposit"]
        || live["minAmountOut"] != order["minAmountOut"]
        || live["amountOut"] != order["amountOut"]
        || live["expiresAt"] != order["expiresAt"]
    {
        return Err("Order changed. Review another quote.".into());
    }
    let signed = tx::sign_ordered(
        state.clone(),
        clients.clone(),
        order["deposit"]["address"]
            .as_str()
            .unwrap_or_default()
            .into(),
        offer.symbol.clone(),
        offer.network.clone(),
        offer.token.clone(),
        order["amountIn"].as_str().unwrap_or_default().into(),
        format!("GUM {}", funding.id),
        None,
        None,
        UtxoOrder::EarliestAddress,
    )
    .await?;
    if signed.amount != order["amountIn"]
        || signed.to != order["deposit"]["address"]
        || signed.network != offer.network
        || signed.token_address != offer.token
        || !fresh(&order)
        || check_generation(&state, &offer).is_err()
        || !same(
            offer.quote["from"]["chain"].as_str().unwrap_or_default(),
            &signed.from,
            &offer.sender,
        )
        || signed.fee_symbol != order["networkFee"]["feeSymbol"]
        || !matches!((signed.fee_amount.parse::<u128>(),order["networkFee"]["feeAmount"].as_str().and_then(|s|s.parse::<u128>().ok())),(Ok(fee), Some(maximum)) if fee <= maximum)
    {
        tx::cancel_signed_transaction(state, signed.network, signed.from, signed.nonce)?;
        return Err("Wallet, fee or deadline changed. Review another quote.".into());
    }
    tx::send_with_context(state, clients, signed, Some((offer.generation, funding))).await
}

#[tauri::command]
pub(crate) fn gum_recent(state: State<'_, Mutex<AppState>>) -> Result<Vec<String>, String> {
    let state = state.lock().map_err(|_| "Wallet unavailable")?;
    let wallet = state
        .wallet
        .as_ref()
        .filter(|_| !state.locked)
        .ok_or("Unlock your wallet")?;
    Ok(wallet
        .operations
        .iter()
        .rev()
        .filter_map(|operation| {
            let funding = operation.gum.as_ref()?;
            funding.verified.is_none().then(|| funding.id.clone())
        })
        .collect())
}

#[tauri::command]
pub(crate) async fn gum_status(
    state: State<'_, Mutex<AppState>>,
    clients: State<'_, ProviderClients>,
    id: String,
) -> Result<Value, String> {
    settlement::status(state, clients, id).await
}

#[cfg(test)]
#[path = "../tests/commands/gum.rs"]
mod tests;
