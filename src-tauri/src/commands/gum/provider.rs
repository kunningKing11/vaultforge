//! Network boundary for GUM orders: the API, chain reads, and broadcasts.
use super::{
    API,
    plan::{Action, Step, Transfer},
    read_order, response, simulate,
};
use crate::{
    providers::{
        self,
        evm::EvmFeeEstimate,
        http::{http_get_json, json_rpc_result, rpc_post, rpc_post_network},
    },
    registry::network_by_id,
    swap_solana::SolanaRpc,
    tx::tx_status::TxStatus,
};
use serde_json::{Value, json};
use solana_transaction::versioned::VersionedTransaction;
use std::future::Future;

/// What the next step may be signed with.
pub(super) enum Authorization {
    Evm {
        nonce: u64,
        gas_limit: u64,
        fees: EvmFeeEstimate,
    },
    /// The step's own bytes already fix every other term.
    Fixed,
}

pub(super) struct Preflight {
    /// Highest network fee of the next step.
    pub(super) fee: u128,
    /// Highest network fee of every step still to sign.
    pub(super) total: u128,
    /// Later steps that can only be simulated once earlier ones confirm.
    pub(super) deferred: bool,
    pub(super) next: Authorization,
}

/// An earlier step of the same order.
pub(super) struct Signed<'a> {
    pub(super) step: &'a Step,
    /// Its transaction ID, once the chain includes it.
    pub(super) landed: Option<String>,
}

pub(super) trait Provider {
    fn order(&self, id: &str) -> impl Future<Output = Result<Value, String>> + Send;
    fn report(
        &self,
        id: &str,
        n: u64,
        body: &Value,
    ) -> impl Future<Output = Result<Value, String>> + Send;
    /// Checks chain state and simulates the unsigned steps on top of the
    /// `signed` ones. Signs nothing.
    fn preflight(
        &self,
        transfer: &Transfer,
        signed: &[Signed<'_>],
        steps: &[&Step],
    ) -> impl Future<Output = Result<Preflight, String>> + Send;
    fn broadcast(
        &self,
        network: &str,
        raw: &str,
    ) -> impl Future<Output = Result<String, String>> + Send;
    /// Prompt inclusion evidence, which may not be final yet.
    fn inclusion(
        &self,
        network: &str,
        hash: &str,
    ) -> impl Future<Output = Result<Option<TxStatus>, String>> + Send;
    fn pause(&self) -> impl Future<Output = ()> + Send {
        tokio::time::sleep(std::time::Duration::from_secs(2))
    }
}

async fn evm_simulation(
    client: &reqwest::Client,
    config: &providers::evm::EvmNetworkConfig,
    request: &Value,
) -> Result<Value, String> {
    let urls = simulate::trace_call_urls(&config.id);
    if urls.is_empty() {
        let reply = rpc_post_network(client, &config.id, config.rpc_url()?, request).await?;
        return json_rpc_result(&reply, "Simulation").cloned();
    }
    let batch = simulate::batch_request(request)?;
    let mut last = Err("No simulation endpoint".into());
    for url in urls {
        last = match rpc_post(client, url, &batch).await {
            Ok(reply) => json_rpc_result(&reply, "Simulation")
                .and_then(|trace| simulate::batch_result(request, trace)),
            Err(error) => Err(error),
        };
        if last.is_ok() {
            break;
        }
    }
    last
}

async fn evm(
    client: &reqwest::Client,
    transfer: &Transfer,
    steps: &[&Step],
) -> Result<Preflight, String> {
    let config =
        providers::evm::evm_config_by_id(&transfer.network).ok_or("Unknown source network")?;
    providers::evm::verify_evm_chain(client, config).await?;
    let mut calls = vec![];
    let mut spenders = vec![];
    for step in steps {
        let Action::Evm { call, spender, gas } = &step.action else {
            return Err("GUM mixed steps of different networks".into());
        };
        calls.push((call.clone(), *gas));
        if let Some(spender) = spender {
            spenders.push(super::plan::account(&transfer.network, spender)?);
        }
    }
    let first = steps.first().ok_or("GUM order has no steps left")?;
    let (first_call, hint) = calls.first().ok_or("GUM order has no steps left")?;
    let used = if first.exact {
        vec![]
    } else {
        let request = simulate::evm_request(transfer, &calls)?;
        let result = evm_simulation(client, config, &request)
            .await
            .map_err(|_| {
                format!(
                    "{} could not simulate this route, so it was not signed. Try again or choose a deposit route.",
                    config.name
                )
            })?;
        simulate::check_evm(transfer, &spenders, calls.len(), &result)?
    };
    let mut estimate =
        providers::evm::estimate_evm_call(client, config, &transfer.sender, first_call).await?;
    if !first.exact {
        // Router calls read live pool state, so their gas moves between blocks.
        estimate.gas_limit = estimate
            .gas_limit
            .checked_mul(5)
            .map(|gas| (gas / 4).max(*hint))
            .ok_or("Gas estimate is too large")?;
    }
    let price = estimate.fees.max_fee_per_gas;
    let fee = providers::evm::evm_max_native_fee(estimate.gas_limit, price)?;
    let ceiling = providers::evm::with_fee_headroom(price)?;
    let mut gas = u128::from(estimate.gas_limit);
    if !first.exact {
        gas = gas * 3 / 2;
        for (used, (_, hint)) in used.iter().zip(&calls).skip(1) {
            gas += simulate::gas_ceiling(*used, *hint);
        }
    }
    let total = gas
        .checked_mul(ceiling)
        .ok_or("Network fee is too large")?
        .max(fee);
    let balance =
        providers::evm::fetch_evm_native_balance(client, config, &transfer.sender).await?;
    let value = calls
        .iter()
        .try_fold(fee, |sum, (call, _)| sum.checked_add(call.value))
        .ok_or("Network fee is too large")?;
    if balance < value {
        return Err(format!(
            "Insufficient {} for this route and its network fee",
            config.native_asset.symbol
        ));
    }
    let nonce = providers::evm::fetch_evm_nonce(client, config, &transfer.sender).await?;
    Ok(Preflight {
        fee,
        total,
        deferred: false,
        next: Authorization::Evm {
            nonce,
            gas_limit: estimate.gas_limit,
            fees: estimate.fees,
        },
    })
}

async fn tron(
    client: &reqwest::Client,
    transfer: &Transfer,
    steps: &[&Step],
) -> Result<Preflight, String> {
    let config = network_by_id("tron").ok_or("Unknown source network")?;
    let (mut fee, mut total, mut value) = (None, 0u128, 0u128);
    for (index, step) in steps.iter().enumerate() {
        let Action::Tron {
            call,
            spender,
            fee: limit,
            ..
        } = &step.action
        else {
            return Err("GUM mixed steps of different networks".into());
        };
        fee.get_or_insert(u128::from(*limit));
        total += u128::from(*limit);
        value += call.value;
        if index == 0 && !call.data.is_empty() {
            let url = format!("{}/wallet/triggerconstantcontract", config.rpc_url()?);
            let reply = rpc_post(client, &url, &simulate::tron_request(transfer, call)?).await?;
            let spenders = spender
                .iter()
                .map(|s| super::plan::account("tron", s))
                .collect::<Result<Vec<_>, _>>()?;
            // A plain deposit pays out later, in another transaction.
            let last = steps.len() == 1 && !step.exact;
            simulate::check_tron(transfer, call, &spenders, &reply, last)?;
        }
    }
    if providers::tron::fetch_tron_native_balance(client, &transfer.sender).await? < value {
        return Err("Insufficient TRX for this route".into());
    }
    Ok(Preflight {
        fee: fee.ok_or("GUM order has no steps left")?,
        total,
        deferred: steps.len() > 1,
        next: Authorization::Fixed,
    })
}

async fn solana(
    client: &reqwest::Client,
    transfer: &Transfer,
    signed: &[Signed<'_>],
    steps: &[&Step],
) -> Result<Preflight, String> {
    let mut landed = simulate::Landed::default();
    let mut queue = vec![];
    for step in signed {
        if let Some(hash) = &step.landed {
            let proof = client
                .swap_rpc(
                    "getTransaction",
                    json!([hash,{"encoding":"jsonParsed","commitment":"confirmed","maxSupportedTransactionVersion":0}]),
                )
                .await?;
            landed.add(&proof, hash, &transfer.sender)?;
        } else {
            queue.push(solana_parts(step.step)?);
        }
    }
    let waiting = queue.len();
    let mut transfer = transfer.clone();
    if steps.iter().any(|step| step.exact) {
        // A plain deposit pays out later, in another transaction.
        transfer.output = None;
    }
    for step in steps {
        queue.push(solana_parts(step)?);
    }
    let (fee, total) = simulate::solana(client, &transfer, &landed, &queue, waiting).await?;
    Ok(Preflight {
        fee,
        total,
        deferred: false,
        next: Authorization::Fixed,
    })
}

fn solana_parts(step: &Step) -> Result<(&VersionedTransaction, &str), String> {
    match &step.action {
        Action::Solana {
            transaction, raw, ..
        } => Ok((transaction, raw)),
        _ => Err("GUM mixed steps of different networks".into()),
    }
}

/// SegWit signatures commit to the amounts a PSBT claims, so check every
/// claimed input against the address's real unspent outputs.
pub(super) fn check_inputs(psbt: &bitcoin::psbt::Psbt, utxos: &Value) -> Result<(), String> {
    let utxos = utxos.as_array().ok_or("Bitcoin outputs are unavailable")?;
    for (input, details) in psbt.unsigned_tx.input.iter().zip(&psbt.inputs) {
        let outpoint = input.previous_output;
        let value = details.witness_utxo.as_ref().map(|u| u.value.to_sat());
        if !utxos.iter().any(|utxo| {
            utxo["txid"] == outpoint.txid.to_string()
                && utxo["vout"] == outpoint.vout
                && utxo["value"].as_u64() == value
        }) {
            return Err("GUM's Bitcoin transaction spends an unknown output".into());
        }
    }
    Ok(())
}

pub(super) struct Live<'a>(pub(super) &'a reqwest::Client);

impl Provider for Live<'_> {
    async fn order(&self, id: &str) -> Result<Value, String> {
        read_order(self.0, id).await
    }

    async fn report(&self, id: &str, n: u64, body: &Value) -> Result<Value, String> {
        let order = response(
            self.0
                .post(format!("{API}/orders/{id}/steps/{n}"))
                .json(body),
        )
        .await?;
        if order["id"] != id {
            return Err("GUM returned a different order".into());
        }
        Ok(order)
    }

    async fn preflight(
        &self,
        transfer: &Transfer,
        signed: &[Signed<'_>],
        steps: &[&Step],
    ) -> Result<Preflight, String> {
        match &steps.first().ok_or("GUM order has no steps left")?.action {
            Action::Evm { .. } => evm(self.0, transfer, steps).await,
            Action::Tron { .. } => tron(self.0, transfer, steps).await,
            Action::Solana { .. } => {
                let mut result = solana(self.0, transfer, signed, steps).await;
                // Nodes can lag a moment behind the transaction that just landed.
                for _ in 0..3 {
                    if result.is_ok() || signed.iter().all(|step| step.landed.is_none()) {
                        break;
                    }
                    self.pause().await;
                    result = solana(self.0, transfer, signed, steps).await;
                }
                result
            }
            Action::Bitcoin { psbt, fee } => {
                let config = network_by_id("bitcoin").ok_or("Unknown source network")?;
                let url = format!("{}/address/{}/utxo", config.api_url()?, transfer.sender);
                check_inputs(psbt, &http_get_json(self.0, &url).await?)?;
                Ok(Preflight {
                    fee: u128::from(*fee),
                    total: u128::from(*fee),
                    deferred: false,
                    next: Authorization::Fixed,
                })
            }
            Action::Manual => Err("This deposit has no signing steps".into()),
        }
    }

    async fn broadcast(&self, network: &str, raw: &str) -> Result<String, String> {
        if let Some(config) = providers::evm::evm_config_by_id(network) {
            providers::evm::broadcast_evm_tx(self.0, config, raw).await
        } else if network == "solana" {
            providers::solana::broadcast_solana_transaction(self.0, raw).await
        } else {
            Err("GUM broadcasts this network's transactions".into())
        }
    }

    async fn inclusion(&self, network: &str, hash: &str) -> Result<Option<TxStatus>, String> {
        if let Some(config) = providers::evm::evm_config_by_id(network) {
            providers::evm::fetch_evm_tx_inclusion(self.0, config, hash).await
        } else {
            providers::fetch_tx_observation(self.0, network, hash).await
        }
    }
}
