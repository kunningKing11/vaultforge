//! Signs the steps of one reviewed GUM order in sequence. Each signature is
//! saved before anything leaves the wallet, and no step is ever signed twice.
use super::{
    Funding, Record, fresh,
    plan::{self, Action, Step, Transfer},
    provider::{Authorization, Preflight, Provider},
    same,
};
use crate::{
    cctp_execution::{ActionGuard, save_operation},
    derivation::signing_key_from_mnemonic,
    dto::WalletSession,
    operations::{
        EvmAttemptContext, Operation, TransactionAttempt, TransactionStatus, TransactionStep,
    },
    registry::network_by_id,
    state::{AppState, session_from_state},
    tx::{
        evm::{Eip1559TxDraft, sign_eip1559_transfer},
        tx_status::{Execution, TxStatus},
    },
};
use chrono::Utc;
use serde_json::{Value, json};
use std::sync::Mutex;
use zeroize::Zeroizing;

const MAX_WAITS: usize = 60;

/// Order fields that may not change after review.
pub(super) fn same_order(reviewed: &Value, live: &Value) -> Result<(), String> {
    for field in ["id", "quoteId", "from", "to", "amountIn", "deposit"] {
        if reviewed[field] != live[field] {
            return Err(format!("GUM changed the order's {field} after review"));
        }
    }
    for (field, side) in [("sender", "from"), ("recipient", "to")] {
        let chain = reviewed[side]["chain"].as_str().unwrap_or_default();
        if !same(
            chain,
            reviewed[field].as_str().unwrap_or_default(),
            live[field].as_str().unwrap_or("-"),
        ) {
            return Err(format!("GUM changed the order's {field} after review"));
        }
    }
    Ok(())
}

/// Every field that decides what a step signs must stay as reviewed. TRON
/// transactions are built late, so those are checked against the unchanged call.
pub(super) fn same_steps(reviewed: &Value, live: &Value) -> Result<(), String> {
    const TERMS: [&str; 18] = [
        "n",
        "kind",
        "chainId",
        "token",
        "spender",
        "amount",
        "to",
        "data",
        "value",
        "gas",
        "funding",
        "submit",
        "lifetime",
        "psbt",
        "memo",
        "fee",
        "waitForReceipt",
        "transaction",
    ];
    let steps = |order: &Value| order["steps"].as_array().cloned().unwrap_or_default();
    let (before, after) = (steps(reviewed), steps(live));
    let tron = |step: &Value| step["kind"].as_str().is_some_and(|k| k.starts_with("tron"));
    if before.is_empty()
        || before.len() != after.len()
        || before.iter().zip(&after).any(|(before, after)| {
            TERMS.iter().any(|term| {
                !(*term == "transaction" && tron(before)) && before.get(term) != after.get(term)
            })
        })
    {
        return Err("GUM changed the signing steps after review. Nothing more was signed.".into());
    }
    Ok(())
}

fn claim<'a>(
    state: &'a Mutex<AppState>,
    generation: u64,
    operation: &Operation,
) -> Result<ActionGuard<'a>, String> {
    let mut guard = state.lock().map_err(|_| "State lock failed")?;
    if !guard.can_commit_refresh(generation) {
        return Err("Wallet changed".into());
    }
    let network = &operation.source_asset.network;
    let evm = network_by_id(network).is_some_and(|n| n.kind == "evm");
    let sender = if evm {
        operation.sender.to_ascii_lowercase()
    } else {
        operation.sender.clone()
    };
    // Every Bitcoin address of a wallet draws on the same account.
    let sender = if network == "bitcoin" {
        String::new()
    } else {
        sender
    };
    let key = (generation, format!("{network}:{sender}"));
    if !guard.cctp_actions.insert(key.clone()) {
        return Err("An operation is already in progress for this account".into());
    }
    Ok(ActionGuard { state, key })
}

struct Run<'a, P> {
    state: &'a Mutex<AppState>,
    provider: &'a P,
    generation: u64,
    operation: Operation,
    saved: bool,
}

impl<P: Provider + Sync> Run<'_, P> {
    fn funding(&self) -> Result<&Funding, String> {
        self.operation
            .gum
            .as_ref()
            .ok_or_else(|| "GUM order is missing".into())
    }

    /// Applies one change to the latest saved record and persists it. Status
    /// polling may have added evidence since this run last read the record.
    fn modify(
        &mut self,
        change: impl FnOnce(&mut Operation) -> Result<(), String>,
    ) -> Result<(), String> {
        let mut guard = self.state.lock().map_err(|_| "State lock failed")?;
        if !guard.can_commit_refresh(self.generation) {
            return Err("Wallet changed".into());
        }
        let wallet = guard.wallet.as_mut().ok_or("Wallet closed")?;
        let id = &self.funding()?.id;
        let existing = wallet
            .operations
            .iter()
            .find(|op| op.gum.as_ref().is_some_and(|gum| &gum.id == id))
            .cloned();
        let next = if self.saved {
            let current = existing
                .filter(|op| op.id == self.operation.id)
                .ok_or("Saved GUM order is missing")?;
            let mut next = current.clone();
            change(&mut next)?;
            next.updated_at = Utc::now().to_rfc3339();
            save_operation(&mut guard, self.generation, &current, &next)?;
            next
        } else {
            if existing.is_some() {
                return Err("This GUM order was already started".into());
            }
            let mut next = self.operation.clone();
            change(&mut next)?;
            wallet.operations.push(next.clone());
            if let Err(error) = crate::storage::persist_state_wallet(&mut guard) {
                if let Some(wallet) = guard.wallet.as_mut() {
                    wallet.operations.pop();
                }
                return Err(error);
            }
            next
        };
        let operations = guard
            .wallet
            .as_ref()
            .ok_or("Wallet closed")?
            .operations
            .clone();
        guard.evm_nonces.restore_send_operations(&operations);
        self.operation = next;
        self.saved = true;
        Ok(())
    }

    fn update(
        &mut self,
        hash: &str,
        change: impl FnOnce(&mut TransactionAttempt, &mut Record),
    ) -> Result<(), String> {
        self.modify(|next| {
            let attempt = next
                .attempts
                .iter_mut()
                .find(|attempt| attempt.tx_hash == hash)
                .ok_or("Saved GUM transaction is missing")?;
            let record = next
                .gum
                .as_mut()
                .and_then(|gum| gum.records.iter_mut().find(|r| r.tx_hash == hash))
                .ok_or("Saved GUM step is missing")?;
            change(attempt, record);
            attempt.updated_at = Utc::now().to_rfc3339();
            Ok(())
        })
    }

    /// Saves and returns inclusion evidence. A failed transaction is an error.
    async fn included(&mut self, hash: &str) -> Result<bool, String> {
        let attempt = self
            .operation
            .attempts
            .iter()
            .find(|attempt| attempt.tx_hash == hash)
            .ok_or("Saved GUM transaction is missing")?;
        let mut status = attempt.tx_status.clone();
        if status.is_none() {
            let network = self.operation.source_asset.network.clone();
            status = self.provider.inclusion(&network, hash).await?;
            if let Some(found) = status.clone() {
                self.update(hash, |attempt, _| observe(attempt, found))?;
            }
        }
        match status {
            Some(status) if status.execution == Execution::Failed => Err(format!(
                "Transaction {hash} failed on chain. Nothing more was signed."
            )),
            status => Ok(status.is_some()),
        }
    }

    async fn report(&mut self, record: Record) -> Result<Value, String> {
        let hash = &record.tx_hash;
        // Never claim an uncertain broadcast happened without chain evidence.
        if record.broadcast() {
            let uncertain = self.operation.attempts.iter().any(|attempt| {
                &attempt.tx_hash == hash && attempt.status == TransactionStatus::SubmissionUnknown
            });
            if uncertain && !self.included(hash).await? {
                return Err(format!(
                    "Transaction {hash} may or may not have been sent. Do not send it again. Its status is still being checked."
                ));
            }
        }
        let id = self.funding()?.id.clone();
        let order = self
            .provider
            .report(&id, record.n, &record.body)
            .await
            .map_err(|error| {
                format!("Step {} is signed and saved, but GUM did not accept the report: {error}. Continue this order instead of starting another.", record.n)
            })?;
        let index = usize::try_from(record.n - 1).map_err(|_| "Invalid step")?;
        if order["steps"][index]["status"] != "done" {
            return Err(format!("GUM did not record step {}", record.n));
        }
        self.update(hash, |attempt, saved| {
            saved.reported = true;
            if !saved.broadcast() && attempt.status == TransactionStatus::SubmissionUnknown {
                attempt.status = TransactionStatus::Submitted;
                attempt.error = None;
            }
        })?;
        Ok(order)
    }

    fn sign(
        &mut self,
        transfer: &Transfer,
        step: &Step,
        preflight: Preflight,
    ) -> Result<(), String> {
        let mut guard = self.state.lock().map_err(|_| "State lock failed")?;
        if !guard.can_commit_refresh(self.generation) {
            return Err("Wallet changed".into());
        }
        let wallet = guard.wallet.as_ref().ok_or("Wallet closed")?;
        let evm = network_by_id(&transfer.network).is_some_and(|n| n.kind == "evm");
        if !evm
            && wallet.operations.iter().any(|operation| {
                operation.id != self.operation.id
                    && crate::commands::tx::is_unresolved_send(
                        operation,
                        &transfer.network,
                        &transfer.sender,
                    )
            })
        {
            return Err(format!(
                "An unresolved {} transaction is pending. Wait for it before signing another.",
                transfer.network
            ));
        }
        let mnemonic = Zeroizing::new(wallet.mnemonic.clone());
        let passphrase = Zeroizing::new(wallet.bip39_passphrase.clone());
        let mut reserved = None;
        let signed = match (&step.action, preflight.next) {
            (
                Action::Evm { call, .. },
                Authorization::Evm {
                    nonce,
                    gas_limit,
                    fees,
                },
            ) => {
                let chain_id = network_by_id(&transfer.network)
                    .ok_or("Unknown source network")?
                    .chain_id()?;
                let operations = wallet.operations.clone();
                guard.evm_nonces.restore_operations(&operations)?;
                guard.evm_nonces.restore_send_operations(&operations);
                let nonce = guard
                    .evm_nonces
                    .reserve(chain_id, &transfer.sender, nonce)?;
                reserved = Some((chain_id, nonce));
                sign_evm(
                    &mnemonic,
                    &passphrase,
                    transfer,
                    call,
                    chain_id,
                    nonce,
                    gas_limit,
                    &fees,
                )
            }
            (Action::Evm { .. }, _) => Err("Network fee is unavailable".into()),
            (
                Action::Solana {
                    transaction,
                    broadcast,
                    ..
                },
                _,
            ) => sign_solana(&mnemonic, &passphrase, transfer, transaction, *broadcast),
            (Action::Tron { transaction, .. }, _) => transaction
                .clone()
                .ok_or_else(|| "GUM has not prepared this step".into())
                .and_then(|transaction| {
                    crate::tx::tron::sign_tron_unsigned_transfer(
                        &mnemonic,
                        &passphrase,
                        &transfer.sender,
                        transaction,
                    )
                })
                .map(|signed| Signed {
                    raw: signed.raw_tx.to_string(),
                    body: json!({"signature": signed.signature}),
                    signature: signed.signature,
                    nonce: "tapos".into(),
                    evm: None,
                    hash: signed.txid,
                }),
            (Action::Bitcoin { psbt, .. }, _) => {
                crate::tx::bitcoin::sign_psbt(&mnemonic, &passphrase, &transfer.sender, psbt).map(
                    |(hash, raw)| Signed {
                        body: json!({"psbt": raw}),
                        signature: hash.clone(),
                        nonce: "utxo".into(),
                        evm: None,
                        hash,
                        raw,
                    },
                )
            }
            (Action::Manual, _) => Err("This deposit has no signing steps".into()),
        };
        drop(guard);
        let result = signed.and_then(|signed| self.record(step, signed, preflight.fee));
        if result.is_ok() && transfer.network == "bitcoin" {
            let mut guard = self.state.lock().map_err(|_| "State lock failed")?;
            guard.forget_bitcoin_outputs();
        }
        if let Some((chain_id, nonce)) = reserved {
            let mut guard = self.state.lock().map_err(|_| "State lock failed")?;
            if result.is_ok() {
                guard
                    .evm_nonces
                    .begin_broadcast(chain_id, &transfer.sender, nonce)?;
            } else {
                guard
                    .evm_nonces
                    .cancel_unbroadcast(chain_id, &transfer.sender, nonce);
            }
        }
        result
    }

    /// Saves signed bytes as possibly submitted before they leave the wallet.
    fn record(&mut self, step: &Step, signed: Signed, fee: u128) -> Result<(), String> {
        let symbol = network_by_id(&self.operation.source_asset.network)
            .ok_or("Unknown source network")?
            .native_asset
            .symbol
            .clone();
        self.modify(|next| {
            let gum = next.gum.as_mut().ok_or("GUM order is missing")?;
            if gum.records.iter().any(|record| record.n >= step.n)
                || next.attempts.iter().any(|a| a.tx_hash == signed.hash)
            {
                return Err("This step was already signed".into());
            }
            gum.spent = (super::units(&gum.spent)? + fee).to_string();
            gum.records.push(Record {
                n: step.n,
                tx_hash: signed.hash.clone(),
                body: signed.body,
                reported: false,
            });
            next.attempts.push(TransactionAttempt {
                step: if step.funding {
                    TransactionStep::Send
                } else {
                    TransactionStep::Approval
                },
                status: TransactionStatus::SubmissionUnknown,
                tx_hash: signed.hash,
                raw_tx: Some(signed.raw),
                signature: Some(signed.signature),
                fee: Some(format!("{fee} {symbol}")),
                nonce_or_sequence: Some(signed.nonce),
                error: Some("Submission authorized; reconcile before retry".into()),
                updated_at: Utc::now().to_rfc3339(),
                tx_status: None,
                evm_context: signed.evm,
                solana_context: None,
            });
            Ok(())
        })
    }

    async fn broadcast(&mut self, hash: &str) -> Result<(), String> {
        let network = self.operation.source_asset.network.clone();
        let attempt = self
            .operation
            .attempts
            .last()
            .filter(|attempt| attempt.tx_hash == hash)
            .ok_or("Saved GUM transaction is missing")?;
        let raw = attempt.raw_tx.clone().ok_or("Signed bytes are missing")?;
        let evm = attempt
            .evm_context
            .as_ref()
            .map(|c| (c.chain_id, c.from.clone(), c.nonce));
        let result = match self.provider.broadcast(&network, &raw).await {
            Ok(returned)
                if returned == hash || (evm.is_some() && returned.eq_ignore_ascii_case(hash)) =>
            {
                Ok(())
            }
            Ok(_) => Err("The network returned a different transaction ID".to_string()),
            Err(error) => Err(error),
        };
        match result {
            Ok(()) => {
                if let Some((chain_id, from, nonce)) = evm {
                    self.state
                        .lock()
                        .map_err(|_| "State lock failed")?
                        .evm_nonces
                        .mark_broadcast(chain_id, &from, nonce)?;
                }
                self.update(hash, |attempt, _| {
                    if attempt.tx_status.is_none() {
                        attempt.status = TransactionStatus::Submitted;
                        attempt.error = None;
                    }
                })
            }
            Err(error) => {
                self.update(hash, |attempt, _| attempt.error = Some(error.clone()))?;
                Err(format!(
                    "Transaction {hash} may not have been sent: {error}. Do not send it again. Its status is still being checked."
                ))
            }
        }
    }

    async fn advance(&mut self) -> Result<(), String> {
        let (id, reviewed) = {
            let funding = self.funding()?;
            (funding.id.clone(), funding.order.clone())
        };
        let transfer = self.transfer()?;
        let budget = super::units(
            reviewed["networkFee"]["feeAmount"]
                .as_str()
                .unwrap_or_default(),
        )?;
        let mut live = self.provider.order(&id).await?;
        let mut waits = 0;
        loop {
            same_order(&reviewed, &live)?;
            same_steps(&reviewed, &live)?;
            let minimum =
                |order: &Value| super::units(order["minAmountOut"].as_str().unwrap_or_default());
            if minimum(&live)? < minimum(&reviewed)? {
                return Err("GUM lowered the minimum output after review".into());
            }
            let pending = self
                .funding()?
                .records
                .iter()
                .find(|r| !r.reported)
                .cloned();
            if let Some(record) = pending {
                live = self.report(record).await?;
                continue;
            }
            if !matches!(
                live["status"].as_str(),
                Some("awaiting_signature" | "executing")
            ) {
                return Ok(());
            }
            let steps = plan::check(&transfer, &live)?;
            let left: Vec<&Step> = steps.iter().filter(|step| !step.done).collect();
            let Some(next) = left.first() else {
                return Ok(());
            };
            let records = &self.funding()?.records;
            if records.iter().any(|record| record.n >= next.n) {
                return Err("GUM asked to sign a finished step again. Nothing was signed.".into());
            }
            // A finished step this wallet did not sign would mean a foreign order.
            if records.len() as u64 != next.n - 1 {
                return Err("GUM marked a step this wallet did not sign".into());
            }
            let funded = self
                .operation
                .attempts
                .iter()
                .any(|attempt| attempt.step == TransactionStep::Send);
            if !funded && !fresh(&live) {
                return Err("Order expired before it was signed. Compare routes again.".into());
            }
            let ready = match records.last().cloned() {
                // GUM submits signed-only Solana steps together, after the last one.
                Some(last) if !last.returned() => self.included(&last.tx_hash).await?,
                _ => true,
            };
            if !ready
                || matches!(
                    next.action,
                    Action::Tron {
                        transaction: None,
                        ..
                    }
                )
            {
                waits += 1;
                if waits > MAX_WAITS {
                    return Err(
                        "The previous step is still confirming. Continue this order shortly."
                            .into(),
                    );
                }
                self.provider.pause().await;
                if ready {
                    live = self.provider.order(&id).await?;
                }
                continue;
            }
            let mut signed = vec![];
            if matches!(next.action, Action::Solana { .. }) {
                // Later Solana transactions may build on any earlier one.
                let records = self.funding()?.records.clone();
                for (step, record) in steps.iter().zip(records) {
                    let hash = record.tx_hash;
                    let landed = self.included(&hash).await?.then_some(hash);
                    signed.push(super::provider::Signed { step, landed });
                }
            }
            let preflight = self.provider.preflight(&transfer, &signed, &left).await?;
            let spent = super::units(&self.funding()?.spent)?;
            if spent
                .checked_add(preflight.fee)
                .is_none_or(|total| total > budget)
            {
                return Err(
                    "The network fee rose above the reviewed maximum. Nothing more was signed."
                        .into(),
                );
            }
            if !funded && !fresh(&live) {
                return Err("Order expired before it was signed. Compare routes again.".into());
            }
            let next = (*next).clone();
            self.sign(&transfer, &next, preflight)?;
            let record = self
                .funding()?
                .records
                .last()
                .cloned()
                .ok_or("Saved GUM step is missing")?;
            if record.broadcast() {
                self.broadcast(&record.tx_hash).await?;
            }
        }
    }

    fn transfer(&self) -> Result<Transfer, String> {
        let guard = self.state.lock().map_err(|_| "State lock failed")?;
        let wallet = guard.wallet.as_ref().ok_or("Wallet closed")?;
        let funding = self.funding()?;
        super::transfer(
            wallet,
            &self.operation.source_asset.network,
            &funding.destination,
            &funding.order,
            super::units(&funding.native_fee)?,
        )
    }
}

fn observe(attempt: &mut TransactionAttempt, found: TxStatus) {
    attempt.status = if found.execution == Execution::Failed {
        TransactionStatus::Failed
    } else {
        TransactionStatus::Submitted
    };
    attempt.error =
        (found.execution == Execution::Failed).then(|| "Transaction failed on chain".into());
    attempt.tx_status = Some(found);
}

struct Signed {
    hash: String,
    raw: String,
    signature: String,
    nonce: String,
    body: Value,
    evm: Option<EvmAttemptContext>,
}

#[allow(clippy::too_many_arguments)]
fn sign_evm(
    mnemonic: &str,
    passphrase: &str,
    transfer: &Transfer,
    call: &crate::tx::evm::EvmCall,
    chain_id: u64,
    nonce: u64,
    gas_limit: u64,
    fees: &crate::providers::evm::EvmFeeEstimate,
) -> Result<Signed, String> {
    let key = signing_key_from_mnemonic(mnemonic, passphrase)?;
    let private: Zeroizing<[u8; 32]> = Zeroizing::new(key.to_bytes().into());
    if !crate::derivation::ethereum_address_from_private_key(&private)?
        .eq_ignore_ascii_case(&transfer.sender)
    {
        return Err("Signing key does not match the order's sender".into());
    }
    let (_, hash, raw, r, s) = sign_eip1559_transfer(&Eip1559TxDraft {
        signing_key: &key,
        chain_id,
        nonce,
        max_priority_fee_per_gas: fees.max_priority_fee_per_gas,
        max_fee_per_gas: fees.max_fee_per_gas,
        gas_limit,
        to: &call.to,
        value: call.value,
        data: &call.data,
    })?;
    Ok(Signed {
        body: json!({"txHash": hash}),
        signature: format!("0x{r}{s}"),
        nonce: nonce.to_string(),
        evm: Some(EvmAttemptContext {
            chain_id,
            from: transfer.sender.clone(),
            to: call.to.clone(),
            value: call.value.to_string(),
            data: hex::encode(&call.data),
            nonce,
            gas_limit,
            max_fee_per_gas: fees.max_fee_per_gas.to_string(),
            max_priority_fee_per_gas: fees.max_priority_fee_per_gas.to_string(),
            provisional_burn_fee: None,
            provisional_destination_fee: "0".into(),
        }),
        hash,
        raw,
    })
}

fn sign_solana(
    mnemonic: &str,
    passphrase: &str,
    transfer: &Transfer,
    transaction: &solana_transaction::versioned::VersionedTransaction,
    broadcast: bool,
) -> Result<Signed, String> {
    let (hash, raw) = crate::tx::solana::sign_first_signature(
        mnemonic,
        passphrase,
        &transfer.sender,
        transaction,
    )?;
    let blockhash = transaction.message.recent_blockhash().to_string();
    Ok(Signed {
        body: if broadcast {
            json!({"txHash": hash})
        } else {
            json!({"signed": [raw]})
        },
        signature: hash.clone(),
        nonce: blockhash,
        evm: None,
        hash,
        raw,
    })
}

/// Starts a reviewed order or continues a saved one.
pub(super) async fn run<P: Provider + Sync>(
    state: &Mutex<AppState>,
    provider: &P,
    generation: u64,
    operation: Operation,
    saved: bool,
) -> Result<WalletSession, String> {
    let _guard = claim(state, generation, &operation)?;
    let mut run = Run {
        state,
        provider,
        generation,
        operation,
        saved,
    };
    run.advance().await?;
    let guard = state.lock().map_err(|_| "State lock failed")?;
    Ok(session_from_state(&guard))
}

#[cfg(test)]
#[path = "../../tests/commands/gum/engine.rs"]
mod tests;
