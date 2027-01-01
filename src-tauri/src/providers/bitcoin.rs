use crate::derivation::{
    BITCOIN_BIP84_GAP_LIMIT, BitcoinAccount, BitcoinBranch, BitcoinDerivedAddress, BitcoinKeyOrigin,
};
use crate::dto::{BitcoinSendPreview, BitcoinUtxoOption};
use crate::providers::http::{
    http_get_json, http_get_json_with_client, http_post_text, optional_tx_hash, optional_tx_height,
};
use crate::registry::{NetworkConfig, network_by_id};
use crate::tx::bitcoin::{
    BitcoinSignedTransfer, bitcoin_auto_utxo_count, bitcoin_estimated_vbytes,
    bitcoin_min_utxo_count, bitcoin_selection_terms, bitcoin_signed_transfer,
    bitcoin_spendable_utxos,
};
use crate::tx::tx_status::{Execution, Finality, TxStatus, legacy_tx_status};
use crate::utxo::{Utxo, UtxoOrder, UtxoSet, covering_address, sort_by_address};
use std::collections::VecDeque;
use std::sync::Arc;
use tokio::sync::{OwnedSemaphorePermit, Semaphore};
use tokio::task::JoinSet;

const BITCOIN_SCAN_BATCH_SIZE: u32 = 2;
// Application settlement policy; Bitcoin does not provide irreversible finality.
const BITCOIN_SETTLEMENT_CONFIRMATIONS: u64 = 6;
pub(crate) const BITCOIN_SCAN_MAX_INDEX: u32 = 1_000;
const BITCOIN_UTXO_CONCURRENCY: usize = 4;

#[derive(Clone, Debug)]
pub(crate) struct BitcoinAddressSnapshot {
    pub(crate) derived: BitcoinDerivedAddress,
    pub(crate) balance: u128,
    pub(crate) used: bool,
}

#[derive(Clone)]
pub(crate) struct BitcoinAccountSnapshot {
    account: BitcoinAccount,
    addresses: Vec<BitcoinAddressSnapshot>,
    /// Outputs from the last portfolio refresh, until the wallet spends any.
    outputs: Option<UtxoSet<BitcoinDerivedAddress>>,
}

impl BitcoinAccountSnapshot {
    pub(crate) fn new(account: BitcoinAccount) -> Self {
        Self {
            account,
            addresses: vec![],
            outputs: None,
        }
    }

    /// Reads the outputs behind the balances just scanned.
    pub(crate) async fn load_outputs(&mut self, client: &reqwest::Client) -> Result<(), String> {
        self.outputs = Some(fetch_bitcoin_account_utxos(client, self).await?);
        Ok(())
    }

    pub(crate) fn forget_outputs(&mut self) {
        self.outputs = None;
    }

    pub(crate) fn account(&self) -> &BitcoinAccount {
        &self.account
    }

    pub(crate) fn total_balance(&self) -> Result<u128, String> {
        self.addresses.iter().try_fold(0u128, |total, item| {
            total
                .checked_add(item.balance)
                .ok_or_else(|| "Bitcoin account balance overflowed".to_string())
        })
    }

    pub(crate) fn next_receive_address(&self) -> Option<&BitcoinDerivedAddress> {
        let next_index = match self
            .addresses
            .iter()
            .filter(|item| item.derived.origin.branch == BitcoinBranch::External && item.used)
            .map(|item| item.derived.origin.index)
            .max()
        {
            Some(index) => index.checked_add(1)?,
            None => 0,
        };
        self.addresses
            .iter()
            .find(|item| {
                item.derived.origin == BitcoinKeyOrigin::external(next_index) && !item.used
            })
            .map(|item| &item.derived)
    }

    /// Returns the first unused change address after the highest used change
    /// index, so spending never reuses a change address.
    pub(crate) fn next_change_address(&self) -> Option<&BitcoinDerivedAddress> {
        let next_index = match self
            .addresses
            .iter()
            .filter(|item| item.derived.origin.branch == BitcoinBranch::Change && item.used)
            .map(|item| item.derived.origin.index)
            .max()
        {
            Some(index) => index.checked_add(1)?,
            None => 0,
        };
        self.addresses
            .iter()
            .find(|item| item.derived.origin == BitcoinKeyOrigin::change(next_index) && !item.used)
            .map(|item| &item.derived)
    }

    fn funded_addresses(&self) -> impl Iterator<Item = &BitcoinDerivedAddress> {
        self.addresses
            .iter()
            .filter(|item| item.balance > 0)
            .map(|item| &item.derived)
    }
}

pub(crate) type BitcoinUtxo = Utxo<BitcoinDerivedAddress>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct BitcoinAddressStats {
    pub(crate) balance: u128,
    pub(crate) used: bool,
}

struct BitcoinBranchScan {
    branch: BitcoinBranch,
    next_index: u32,
    consecutive_unused: u32,
    complete: bool,
    addresses: Vec<BitcoinAddressSnapshot>,
}

impl BitcoinBranchScan {
    fn new(branch: BitcoinBranch) -> Self {
        Self {
            branch,
            next_index: 0,
            consecutive_unused: 0,
            complete: false,
            addresses: vec![],
        }
    }

    fn record(
        &mut self,
        derived: BitcoinDerivedAddress,
        stats: BitcoinAddressStats,
    ) -> Result<(), String> {
        if derived.origin.branch != self.branch {
            return Err("Bitcoin scan result does not match its branch".to_string());
        }
        if stats.used {
            self.consecutive_unused = 0;
        } else {
            self.consecutive_unused = self.consecutive_unused.saturating_add(1);
        }
        self.addresses.push(BitcoinAddressSnapshot {
            derived,
            balance: stats.balance,
            used: stats.used,
        });
        if self.consecutive_unused >= BITCOIN_BIP84_GAP_LIMIT {
            self.complete = true;
        }
        Ok(())
    }
}

fn bitcoin_api_url() -> Result<&'static str, String> {
    network_by_id("bitcoin")
        .ok_or_else(|| "Bitcoin is missing from the network registry".to_string())?
        .api_url()
}

/// Parses Esplora chain and mempool totals into balance and address usage.
pub(crate) fn parse_bitcoin_address_stats(
    json: &serde_json::Value,
) -> Result<BitcoinAddressStats, String> {
    let chain = json
        .get("chain_stats")
        .ok_or_else(|| "Bitcoin address response is missing chain_stats".to_string())?;
    let mempool = json
        .get("mempool_stats")
        .ok_or_else(|| "Bitcoin address response is missing mempool_stats".to_string())?;
    let funded = required_u128(chain, "funded_txo_sum")?;
    let spent = required_u128(chain, "spent_txo_sum")?;
    let mempool_funded = required_u128(mempool, "funded_txo_sum")?;
    let mempool_spent = required_u128(mempool, "spent_txo_sum")?;
    let total_funded = funded
        .checked_add(mempool_funded)
        .ok_or_else(|| "Bitcoin funded balance overflowed".to_string())?;
    let total_spent = spent
        .checked_add(mempool_spent)
        .ok_or_else(|| "Bitcoin spent balance overflowed".to_string())?;
    let balance = total_funded
        .checked_sub(total_spent)
        .ok_or_else(|| "Bitcoin address response spends more than it funds".to_string())?;
    let chain_tx_count = required_u128(chain, "tx_count")?;
    let mempool_tx_count = required_u128(mempool, "tx_count")?;

    Ok(BitcoinAddressStats {
        balance,
        used: chain_tx_count > 0 || mempool_tx_count > 0,
    })
}

fn required_u128(json: &serde_json::Value, field: &str) -> Result<u128, String> {
    json.get(field)
        .and_then(serde_json::Value::as_u64)
        .map(u128::from)
        .ok_or_else(|| format!("Bitcoin address response is missing {field}"))
}

/// Scans receive and change addresses until each branch reaches the gap limit.
pub(crate) async fn scan_bitcoin_account(
    client: &reqwest::Client,
    account: &BitcoinAccount,
) -> Result<BitcoinAccountSnapshot, String> {
    let api_url = bitcoin_api_url()?.to_string();
    let mut scans = [
        BitcoinBranchScan::new(BitcoinBranch::External),
        BitcoinBranchScan::new(BitcoinBranch::Change),
    ];

    while scans.iter().any(|scan| !scan.complete) {
        let mut pending = Vec::new();
        for scan in scans.iter_mut().filter(|scan| !scan.complete) {
            if scan.next_index >= BITCOIN_SCAN_MAX_INDEX {
                return Err(format!(
                    "Bitcoin {:?} address scan exceeded its safety limit",
                    scan.branch
                ));
            }
            let end = scan
                .next_index
                .saturating_add(BITCOIN_SCAN_BATCH_SIZE)
                .min(BITCOIN_SCAN_MAX_INDEX);
            for index in scan.next_index..end {
                let origin = match scan.branch {
                    BitcoinBranch::External => BitcoinKeyOrigin::external(index),
                    BitcoinBranch::Change => BitcoinKeyOrigin::change(index),
                };
                pending.push(account.derive_address(origin)?);
            }
            scan.next_index = end;
        }

        let mut results = fetch_bitcoin_address_batch(client, &api_url, pending).await?;
        results.sort_by_key(|(derived, _)| derived.origin);
        for (derived, stats) in results {
            let scan = scans
                .iter_mut()
                .find(|scan| scan.branch == derived.origin.branch)
                .ok_or_else(|| "Bitcoin scan returned an unknown branch".to_string())?;
            if scan.complete {
                continue;
            }
            scan.record(derived, stats)?;
        }
    }

    let mut addresses = scans
        .into_iter()
        .flat_map(|scan| scan.addresses)
        .collect::<Vec<_>>();
    addresses.sort_by_key(|item| item.derived.origin);
    Ok(BitcoinAccountSnapshot {
        account: account.clone(),
        addresses,
        outputs: None,
    })
}

async fn fetch_bitcoin_address_batch(
    client: &reqwest::Client,
    api_url: &str,
    addresses: Vec<BitcoinDerivedAddress>,
) -> Result<Vec<(BitcoinDerivedAddress, BitcoinAddressStats)>, String> {
    let mut tasks = JoinSet::new();
    let address_limiter = Arc::new(Semaphore::new(BITCOIN_UTXO_CONCURRENCY));
    for derived in addresses {
        let client = client.clone();
        let url = format!("{api_url}/address/{}", derived.address);
        let task_limiter = Arc::clone(&address_limiter);
        let permit = task_limiter
            .acquire_owned()
            .await
            .map_err(|error| format!("Bitcoin address scan limiter closed: {error}"))?;
        tasks.spawn(async move {
            let _permit = permit;
            let json = http_get_json_with_client(&client, &url).await?;
            let stats = parse_bitcoin_address_stats(&json)?;
            Ok::<_, String>((derived, stats))
        });
    }

    let mut results = Vec::new();
    while let Some(result) = tasks.join_next().await {
        results
            .push(result.map_err(|error| format!("Bitcoin address scan task failed: {error}"))??);
    }
    Ok(results)
}

pub(crate) fn parse_bitcoin_utxos(
    json: &serde_json::Value,
    owner: &BitcoinDerivedAddress,
) -> Result<Vec<BitcoinUtxo>, String> {
    let items = json
        .as_array()
        .ok_or_else(|| "Bitcoin UTXO response is not an array".to_string())?;
    let mut utxos = vec![];
    for item in items {
        let txid = item["txid"]
            .as_str()
            .ok_or_else(|| "Bitcoin UTXO missing txid".to_string())?
            .to_ascii_lowercase();
        if txid.len() != 64 || !txid.chars().all(|c| c.is_ascii_hexdigit()) {
            return Err("Bitcoin UTXO txid is invalid".to_string());
        }
        let vout = item["vout"]
            .as_u64()
            .ok_or_else(|| "Bitcoin UTXO missing vout".to_string())?;
        let value = item["value"]
            .as_u64()
            .ok_or_else(|| "Bitcoin UTXO missing value".to_string())?;
        let confirmed = item["status"]["confirmed"]
            .as_bool()
            .ok_or_else(|| "Bitcoin UTXO missing confirmation status".to_string())?;
        utxos.push(BitcoinUtxo {
            txid,
            vout: u32::try_from(vout).map_err(|_| "Bitcoin UTXO vout is too large".to_string())?,
            value,
            confirmed,
            owner: owner.clone(),
        });
    }
    sort_bitcoin_utxos(&mut utxos);
    Ok(utxos)
}

async fn fetch_bitcoin_account_utxos(
    client: &reqwest::Client,
    account: &BitcoinAccountSnapshot,
) -> Result<UtxoSet<BitcoinDerivedAddress>, String> {
    let api_url = bitcoin_api_url()?.to_string();
    let mut pending = account.funded_addresses().cloned().collect::<VecDeque<_>>();
    let mut tasks = JoinSet::new();
    let mut utxos = Vec::new();
    let utxo_limiter: Arc<Semaphore> = Arc::new(Semaphore::new(BITCOIN_UTXO_CONCURRENCY));

    while let Some(owner) = pending.pop_front() {
        let task_limiter = Arc::clone(&utxo_limiter);
        let permit = task_limiter
            .acquire_owned()
            .await
            .map_err(|error| format!("Bitcoin UTXO limiter closed: {error}"))?;
        spawn_bitcoin_utxo_fetch(&mut tasks, client, &api_url, owner, permit);
    }

    while let Some(result) = tasks.join_next().await {
        let mut fetched =
            result.map_err(|error| format!("Bitcoin UTXO task failed: {error}"))??;
        utxos.append(&mut fetched);
    }

    sort_bitcoin_utxos(&mut utxos);
    UtxoSet::new(utxos)
}

fn sort_bitcoin_utxos(utxos: &mut [BitcoinUtxo]) {
    utxos.sort_by(|a, b| {
        b.confirmed
            .cmp(&a.confirmed)
            .then(b.value.cmp(&a.value))
            .then(a.txid.cmp(&b.txid))
            .then(a.vout.cmp(&b.vout))
    });
}

fn spawn_bitcoin_utxo_fetch(
    tasks: &mut JoinSet<Result<Vec<BitcoinUtxo>, String>>,
    client: &reqwest::Client,
    api_url: &str,
    owner: BitcoinDerivedAddress,
    permit: OwnedSemaphorePermit,
) {
    let task_client = client.clone();
    let url = format!("{api_url}/address/{}/utxo", owner.address);
    tasks.spawn(async move {
        let _permit = permit;
        let json = http_get_json_with_client(&task_client, &url).await?;
        parse_bitcoin_utxos(&json, &owner)
    });
}

pub(crate) async fn fetch_bitcoin_fee_rate(client: &reqwest::Client) -> Result<u64, String> {
    let json = http_get_json(client, &format!("{}/fee-estimates", bitcoin_api_url()?)).await?;
    parse_bitcoin_fee_rate(&json)
}

/// Selects an Esplora fee estimate and rounds it up to integer sat/vB.
pub(crate) fn parse_bitcoin_fee_rate(json: &serde_json::Value) -> Result<u64, String> {
    for target in ["3", "6", "12", "1"] {
        if let Some(rate) = json[target].as_f64()
            && rate.is_finite()
            && rate > 0.0
        {
            return Ok(rate.ceil().max(1.0) as u64);
        }
    }
    Err("Bitcoin fee estimate response missing usable fee rate".to_string())
}

pub(crate) async fn broadcast_bitcoin_transaction(
    client: &reqwest::Client,
    raw_tx_hex: &str,
) -> Result<String, String> {
    http_post_text(client, &format!("{}/tx", bitcoin_api_url()?), raw_tx_hex)
        .await
        .map(|txid| txid.trim().to_string())
}

pub(crate) async fn fetch_bitcoin_tx_status(
    client: &reqwest::Client,
    txid: &str,
) -> Result<Option<String>, String> {
    Ok(legacy_tx_status(
        crate::providers::fetch_tx_observation(client, "bitcoin", txid).await?,
    ))
}

pub(crate) async fn fetch_bitcoin_tx_observation(
    client: &reqwest::Client,
    config: &NetworkConfig,
    txid: &str,
) -> Result<Option<TxStatus>, String> {
    let api_url = config.api_url()?;
    let url = format!("{api_url}/tx/{txid}/status");
    let json = http_get_json(client, &url).await?;
    let Some(observation) = parse_bitcoin_tx_observation(&json)? else {
        return Ok(None);
    };
    let Some(hash) = observation.block_hash.as_deref() else {
        return Ok(Some(observation));
    };
    let tip = http_get_json(client, &format!("{api_url}/blocks/tip/height")).await?;
    let block_status = http_get_json(client, &format!("{api_url}/block/{hash}/status")).await?;
    finalize_bitcoin_observation(observation, &block_status, &tip)
}

pub(crate) fn finalize_bitcoin_observation(
    mut observation: TxStatus,
    block_status: &serde_json::Value,
    tip: &serde_json::Value,
) -> Result<Option<TxStatus>, String> {
    match block_status["in_best_chain"].as_bool() {
        Some(false) => return Ok(None),
        Some(true) => {}
        None => return Err("Invalid Bitcoin canonical block status".to_string()),
    }
    let height = observation
        .block_height
        .ok_or_else(|| "Missing Bitcoin receipt height".to_string())?;
    if block_status["height"].as_u64() != Some(height) {
        return Err("Bitcoin canonical block height does not match receipt".to_string());
    }
    let tip = tip
        .as_u64()
        .ok_or_else(|| "Invalid Bitcoin tip height".to_string())?;
    let confirmations = tip
        .checked_sub(height)
        .and_then(|depth| depth.checked_add(1))
        .ok_or_else(|| "Bitcoin tip precedes receipt height".to_string())?;
    observation.confirmations = Some(confirmations);
    if confirmations >= BITCOIN_SETTLEMENT_CONFIRMATIONS {
        observation.finality = Finality::Finalized;
    }
    Ok(Some(observation))
}

pub(crate) fn parse_bitcoin_tx_observation(
    json: &serde_json::Value,
) -> Result<Option<TxStatus>, String> {
    match json["confirmed"].as_bool() {
        Some(false) => return Ok(None),
        Some(true) => {}
        None => return Err("Bitcoin transaction status is missing confirmed flag".to_string()),
    }
    let mut observation = TxStatus::new(Execution::Succeeded, Finality::Included);
    observation.block_height = optional_tx_height(json, "block_height")?;
    observation.block_hash = optional_tx_hash(json, "block_hash", "")?;
    Ok(Some(observation))
}

/// Refreshes UTXOs, selects coins, and signs a Bitcoin transfer.
pub(crate) async fn sign_bitcoin_transfer(
    client: &reqwest::Client,
    mnemonic: &str,
    bip39_passphrase: &str,
    from: &str,
    to: &str,
    amount_sats: u64,
    account: &BitcoinAccountSnapshot,
    utxo_count: Option<u32>,
    order: UtxoOrder,
) -> Result<BitcoinSignedTransfer, String> {
    if account.account().primary_address()?.address != from {
        return Err("Bitcoin account does not match the wallet receive address".to_string());
    }
    // Address discovery can be stale while the displayed next receive address has since
    // received funds. Refresh it before querying the used addresses for spendable UTXOs.
    let account = scan_bitcoin_account(client, account.account()).await?;
    let mut utxos = fetch_bitcoin_account_utxos(client, &account)
        .await?
        .into_utxos();
    let fee_rate = fetch_bitcoin_fee_rate(client).await?;
    let utxo_count = match order {
        UtxoOrder::LargestFirst => utxo_count,
        UtxoOrder::EarliestAddress => {
            let (ordered, count) = bitcoin_by_address(&utxos, amount_sats, fee_rate)?;
            utxos = ordered;
            Some(u32::try_from(count).map_err(|_| "Bitcoin UTXO count is too large")?)
        }
    };
    let change_destination = account
        .next_change_address()
        .ok_or_else(|| "Bitcoin change address is unavailable".to_string())?
        .clone();
    bitcoin_signed_transfer(
        mnemonic,
        bip39_passphrase,
        from,
        to,
        amount_sats,
        &utxos,
        fee_rate,
        &change_destination,
        utxo_count,
    )
}

/// Spendable outputs from the earliest address up, and how many are needed.
fn bitcoin_by_address(
    utxos: &[BitcoinUtxo],
    amount_sats: u64,
    fee_rate: u64,
) -> Result<(Vec<BitcoinUtxo>, usize), String> {
    let mut ordered = bitcoin_spendable_utxos(utxos, fee_rate)?;
    sort_by_address(&mut ordered);
    let count = bitcoin_min_utxo_count(&ordered, amount_sats, fee_rate)?;
    Ok((ordered, count))
}

const BITCOIN_PREVIEW_MAX_AGE: std::time::Duration = std::time::Duration::from_secs(15);

/// Room for the note some providers add to a deposit, in virtual bytes.
const BITCOIN_NOTE_VBYTES: u64 = 100;

#[derive(Default)]
pub(crate) struct BitcoinPreviewCache {
    snapshot: tokio::sync::Mutex<Option<(std::time::Instant, BitcoinPreviewInputs)>>,
}

#[derive(Clone)]
struct BitcoinPreviewInputs {
    spendable: Vec<BitcoinUtxo>,
    fee_rate: u64,
}

impl BitcoinPreviewCache {
    pub(crate) async fn preview(
        &self,
        client: &reqwest::Client,
        account: &BitcoinAccountSnapshot,
        amount_sats: u64,
    ) -> Result<BitcoinSendPreview, String> {
        let inputs = self.inputs(client, account).await?;
        estimate_bitcoin_preview(amount_sats, &inputs.spendable, inputs.fee_rate)
    }

    /// Network fee when the earliest addresses are spent first.
    pub(crate) async fn deposit_fee(
        &self,
        client: &reqwest::Client,
        account: &BitcoinAccountSnapshot,
        amount_sats: u64,
    ) -> Result<u64, String> {
        self.inputs(client, account).await?.deposit_fee(amount_sats)
    }

    /// Earliest address that can pay this amount and its fee on its own.
    pub(crate) async fn single_sender(
        &self,
        client: &reqwest::Client,
        account: &BitcoinAccountSnapshot,
        amount_sats: u64,
    ) -> Result<Option<String>, String> {
        self.inputs(client, account)
            .await?
            .single_sender(amount_sats)
    }

    async fn inputs(
        &self,
        client: &reqwest::Client,
        account: &BitcoinAccountSnapshot,
    ) -> Result<BitcoinPreviewInputs, String> {
        self.inputs_with(|| async {
            let outputs = async {
                let cached = account.outputs.as_ref();
                if let Some(utxos) = cached.and_then(|set| set.fresh(BITCOIN_PREVIEW_MAX_AGE)) {
                    return Ok(utxos.to_vec());
                }
                let account = scan_bitcoin_account(client, account.account()).await?;
                Ok(fetch_bitcoin_account_utxos(client, &account)
                    .await?
                    .into_utxos())
            };
            let (utxos, fee_rate) =
                futures_util::future::try_join(outputs, fetch_bitcoin_fee_rate(client)).await?;
            Ok(BitcoinPreviewInputs {
                spendable: bitcoin_spendable_utxos(&utxos, fee_rate)?,
                fee_rate,
            })
        })
        .await
    }

    async fn inputs_with(
        &self,
        load: impl AsyncFnOnce() -> Result<BitcoinPreviewInputs, String>,
    ) -> Result<BitcoinPreviewInputs, String> {
        // Amount edits share the same in-flight load. Start the TTL when the
        // provider reads finish so waiting edits can reuse a slow scan.
        let mut snapshot = self.snapshot.lock().await;
        if let Some((loaded_at, inputs)) = snapshot.as_ref()
            && loaded_at.elapsed() < BITCOIN_PREVIEW_MAX_AGE
        {
            return Ok(inputs.clone());
        }
        let inputs = load().await?;
        *snapshot = Some((std::time::Instant::now(), inputs.clone()));
        Ok(inputs)
    }
}

impl BitcoinPreviewInputs {
    fn deposit_fee(&self, amount_sats: u64) -> Result<u64, String> {
        let (ordered, count) = bitcoin_by_address(&self.spendable, amount_sats, self.fee_rate)?;
        let total = ordered[..count].iter().map(|utxo| utxo.value).sum();
        bitcoin_selection_terms(count, total, amount_sats, self.fee_rate)
            .map(|(fee, _)| fee)
            .ok_or_else(|| "Insufficient BTC balance for amount plus fee".to_string())
    }

    fn single_sender(&self, amount_sats: u64) -> Result<Option<String>, String> {
        let needed = BITCOIN_NOTE_VBYTES
            .checked_mul(self.fee_rate)
            .and_then(|note| amount_sats.checked_add(note))
            .ok_or_else(|| "BTC amount is too large".to_string())?;
        let owner = covering_address(&self.spendable, |count, total| {
            bitcoin_selection_terms(count, total, needed, self.fee_rate).is_some()
        })?;
        Ok(owner.map(|owner| owner.address))
    }
}

fn estimate_bitcoin_preview(
    amount_sats: u64,
    spendable: &[BitcoinUtxo],
    fee_rate: u64,
) -> Result<BitcoinSendPreview, String> {
    let balance_sats = spendable.iter().try_fold(0u64, |total, utxo| {
        total
            .checked_add(utxo.value)
            .ok_or_else(|| "Bitcoin wallet balance overflowed".to_string())
    })?;
    let total_utxos = u32::try_from(spendable.len())
        .map_err(|_| "Bitcoin UTXO count is too large".to_string())?;
    let max_send_sats = if spendable.is_empty() {
        0
    } else {
        bitcoin_estimated_vbytes(spendable.len(), 1)
            .checked_mul(fee_rate)
            .map_or(0, |fee| balance_sats.saturating_sub(fee))
    };

    if amount_sats == 0 || spendable.is_empty() {
        return Ok(BitcoinSendPreview {
            fee_rate_sat_vb: fee_rate,
            total_utxos,
            minimum_utxos: 0,
            auto_utxos: 0,
            balance_sats: balance_sats.to_string(),
            max_send_sats: max_send_sats.to_string(),
            options: vec![],
        });
    }

    let minimum = bitcoin_min_utxo_count(spendable, amount_sats, fee_rate)?;
    let auto = bitcoin_auto_utxo_count(spendable, amount_sats, fee_rate)?;
    let mut options = Vec::with_capacity(spendable.len().saturating_sub(minimum) + 1);
    let mut cumulative = 0u64;
    for (index, utxo) in spendable.iter().enumerate() {
        cumulative = cumulative
            .checked_add(utxo.value)
            .ok_or_else(|| "Bitcoin selected value overflowed".to_string())?;
        let count = index + 1;
        if count < minimum {
            continue;
        }
        let (fee_sats, change_sats) =
            bitcoin_selection_terms(count, cumulative, amount_sats, fee_rate)
                .ok_or_else(|| "Bitcoin UTXO selection estimate is unavailable".to_string())?;
        options.push(BitcoinUtxoOption {
            count: u32::try_from(count)
                .map_err(|_| "Bitcoin UTXO count is too large".to_string())?,
            fee_sats: fee_sats.to_string(),
            change_sats: change_sats.to_string(),
            total_sats: cumulative.to_string(),
        });
    }

    Ok(BitcoinSendPreview {
        fee_rate_sat_vb: fee_rate,
        total_utxos,
        minimum_utxos: u32::try_from(minimum)
            .map_err(|_| "Bitcoin UTXO count is too large".to_string())?,
        auto_utxos: u32::try_from(auto)
            .map_err(|_| "Bitcoin UTXO count is too large".to_string())?,
        balance_sats: balance_sats.to_string(),
        max_send_sats: max_send_sats.to_string(),
        options,
    })
}

#[cfg(test)]
#[path = "../tests/providers/bitcoin.rs"]
mod tests;
