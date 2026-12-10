use super::*;
use crate::cctp_execution::tests::{execution_state, temp_dir};
use crate::dto::Asset;
use crate::swap_routes::RouteProvider;
use sha2::Digest;
use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicU64, Ordering},
};

struct MockRpc {
    submitted: AtomicBool,
    report_only: AtomicBool,
    bad_delivery: AtomicBool,
    fee_account_mint: Mutex<Option<String>>,
    bad_fee_account: AtomicBool,
    still_valid_confirmed: AtomicBool,
    finalized: AtomicBool,
    fail_send: AtomicBool,
    bad_genesis: AtomicBool,
    simulation_error: AtomicBool,
    final_height: AtomicU64,
    blockhash_seed: AtomicU64,
    status_slot: AtomicU64,
    appear_at_expiry: AtomicBool,
    sent: Mutex<Vec<String>>,
    landed_raw: Mutex<Option<String>>,
    accounts: Mutex<std::collections::BTreeMap<String, Value>>,
    epoch: AtomicU64,
    before_send: Mutex<Option<Box<dyn FnOnce() + Send>>>,
}
impl Default for MockRpc {
    fn default() -> Self {
        Self {
            submitted: AtomicBool::new(false),
            report_only: AtomicBool::new(false),
            bad_delivery: AtomicBool::new(false),
            fee_account_mint: Mutex::new(None),
            bad_fee_account: AtomicBool::new(false),
            still_valid_confirmed: AtomicBool::new(false),
            finalized: AtomicBool::new(false),
            fail_send: AtomicBool::new(false),
            bad_genesis: AtomicBool::new(false),
            simulation_error: AtomicBool::new(false),
            final_height: AtomicU64::new(50),
            blockhash_seed: AtomicU64::new(7),
            status_slot: AtomicU64::new(42),
            appear_at_expiry: AtomicBool::new(false),
            sent: Mutex::new(vec![]),
            landed_raw: Mutex::new(None),
            accounts: Mutex::new(std::collections::BTreeMap::new()),
            epoch: AtomicU64::new(4),
            before_send: Mutex::new(None),
        }
    }
}
impl SolanaRpc for MockRpc {
    async fn execute_jupiter(
        &self,
        request: &crate::providers::jupiter::ExecuteRequest<'_>,
    ) -> Result<crate::providers::jupiter::JupiterExecution, String> {
        assert_eq!(request.request_id, "direct-jupiter");
        if let Some(hook) = self.before_send.lock().unwrap().take() {
            hook();
        }
        let tx = encoding::decode(request.signed_transaction_base64).unwrap();
        self.sent
            .lock()
            .unwrap()
            .push(request.signed_transaction_base64.into());
        self.submitted
            .store(!self.report_only.load(Ordering::SeqCst), Ordering::SeqCst);
        if self.fail_send.load(Ordering::SeqCst) {
            return Err("Execution response lost".into());
        }
        Ok(crate::providers::jupiter::JupiterExecution {
            raw_response: json!({"status":"Success", "code":0, "signature":tx.signatures[0].to_string()}),
        })
    }

    async fn swap_rpc(&self, method: &str, params: Value) -> Result<Value, String> {
        Ok(match method {
            "isBlockhashValid" => {
                json!({"value":self.final_height.load(Ordering::SeqCst) <= 100 || (params[1]["commitment"] == "confirmed" && self.still_valid_confirmed.load(Ordering::SeqCst))})
            }
            "getTransaction" => {
                let Some(raw) = self
                    .sent
                    .lock()
                    .unwrap()
                    .last()
                    .cloned()
                    .or_else(|| self.landed_raw.lock().unwrap().clone())
                else {
                    return Ok(Value::Null);
                };
                let tx = encoding::decode(&raw).unwrap();
                let keys = tx.message.static_account_keys();
                let swap = tx
                    .message
                    .instructions()
                    .iter()
                    .find(|ix| {
                        keys[usize::from(ix.program_id_index)] == key(encoding::JUPITER).unwrap()
                    })
                    .unwrap();
                let v2 = swap.data.get(..8) == Some(&sha2::Sha256::digest(b"global:route_v2")[..8]);
                let shared = swap.data.get(..8)
                    == Some(&sha2::Sha256::digest(b"global:shared_accounts_route_v2")[..8]);
                let output_index = swap.accounts[if shared {
                    5
                } else if v2 {
                    2
                } else {
                    3
                }];
                let mint = keys[usize::from(
                    swap.accounts[if shared {
                        7
                    } else if v2 {
                        4
                    } else {
                        5
                    }],
                )]
                .to_string();
                let program = self
                    .accounts
                    .lock()
                    .unwrap()
                    .get(&mint)
                    .and_then(|v| v["owner"].as_str())
                    .unwrap_or(crate::solana_tokens::CLASSIC)
                    .to_string();
                json!({"slot":42,"transaction":[raw,"base64"],"meta":{
                    "err":null,"fee":5000,"preTokenBalances":[],"preBalances":vec![0u64;keys.len()],
                    "postTokenBalances":[{"accountIndex":output_index,"mint":mint,"owner":keys[0].to_string(),"programId":program,
                        "uiTokenAmount":{"decimals":6,"amount": if self.bad_delivery.load(Ordering::SeqCst) {"1"} else {"2000000"}}}]
                }})
            }
            "getGenesisHash" => json!(if self.bad_genesis.load(Ordering::SeqCst) {
                "wrong"
            } else {
                "5eykt4UsFv8P8NJdTREpY1vzqKqZKvdpKuc147dw2N9d"
            }),
            "getLatestBlockhash" => {
                json!({"context":{"slot":42},"value":{"blockhash":solana_hash::Hash::from([self.blockhash_seed.load(Ordering::SeqCst) as u8;32]).to_string(),"lastValidBlockHeight":100}})
            }
            "getBlockHeight" => {
                if self.appear_at_expiry.load(Ordering::SeqCst) {
                    self.submitted.store(true, Ordering::SeqCst);
                }
                json!(self.final_height.load(Ordering::SeqCst))
            }
            "getSlot" => json!(42),
            "getFeeForMessage" => json!({"value":5000}),
            "getBalance" => json!({"value":1_000_000_000u64}),
            "getTokenAccountsByOwner" => json!({"value":[]}),
            "getMultipleAccounts" => {
                json!({"value":params[0].as_array().unwrap().iter().map(|a|self.accounts.lock().unwrap().get(a.as_str().unwrap()).cloned()).collect::<Vec<_>>()})
            }
            "getEpochInfo" => json!({"epoch":self.epoch.load(Ordering::SeqCst)}),
            "getAccountInfo" => {
                if let Some(value) = self
                    .accounts
                    .lock()
                    .unwrap()
                    .get(params[0].as_str().unwrap())
                    .cloned()
                {
                    return Ok(json!({"value":value}));
                }
                if params[1]["encoding"] == "jsonParsed" {
                    json!({"value":{"owner": "TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA", "data":{"parsed":{
                        "type":"account", "info":{"mint":if self.bad_fee_account.load(Ordering::SeqCst) { Some(encoding::WSOL.into()) } else { self.fee_account_mint.lock().unwrap().clone() },"state":"initialized"}
                    }}}})
                } else {
                    json!({"value":null})
                }
            }
            "getMinimumBalanceForRentExemption" => json!(2_039_280),
            "simulateTransaction" => {
                json!({"value":{"err":if self.simulation_error.load(Ordering::SeqCst){json!({"InstructionError":[0,"failure"]})}else{Value::Null},"unitsConsumed":200000}})
            }
            "getSignatureStatuses" => {
                json!({"context":{"slot":self.status_slot.load(Ordering::SeqCst)},"value":[if self.submitted.load(Ordering::SeqCst){json!({"slot":42,"err":null,"confirmationStatus":if self.finalized.load(Ordering::SeqCst){"finalized"}else{"confirmed"}})}else{Value::Null}]})
            }
            "sendTransaction" => {
                let raw = params[0].as_str().unwrap();
                if let Some(hook) = self.before_send.lock().unwrap().take() {
                    hook();
                }
                let tx = encoding::decode(raw).unwrap();
                self.sent.lock().unwrap().push(raw.into());
                self.submitted.store(true, Ordering::SeqCst);
                if self.fail_send.load(Ordering::SeqCst) {
                    return Err("Response lost".into());
                }
                json!(tx.signatures[0].to_string())
            }
            _ => panic!("Unexpected RPC method {method}"),
        })
    }
}
fn runtime() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
}
fn setup() -> (std::path::PathBuf, Arc<Mutex<AppState>>, String) {
    let directory = temp_dir("native-api-swap");
    let state = Arc::new(execution_state(&directory));
    let mut lock = state.lock().unwrap();
    let wallet = lock.wallet.as_mut().unwrap();
    let secret = crate::derivation::solana_secret_key_from_mnemonic(
        &wallet.mnemonic,
        &wallet.bip39_passphrase,
    )
    .unwrap();
    let signer = solana_keypair::keypair_from_seed(&secret)
        .unwrap()
        .pubkey()
        .to_string();
    wallet.addresses.insert("solana".into(), signer.clone());
    wallet.enabled_networks = vec!["solana".into()];
    let (transaction, input, output) = encoding::tests::fixture(&signer);
    wallet.assets = [
        (None, "SOL", 9),
        (Some(input.clone()), "IN", 6),
        (Some(output.clone()), "OUT", 6),
    ]
    .into_iter()
    .map(|(token, symbol, decimals)| Asset {
        solana_token: None,
        transfer_tax: None,
        network: "solana".into(),
        token_address: token,
        symbol: symbol.into(),
        name: symbol.into(),
        unicode_symbol: None,
        decimals,
        balance: "1000000".into(),
        price_usd: 1.,
        change_24h: 0.,
    })
    .collect();
    let api = ApiSwap {
        uniswap_quote: None,
        solana_tokens: None,
        delivery: None,
        jupiter: None,
        provider: RouteProvider::Lifi,
        request_id: "native-request".into(),
        route: vec![],
        transaction: RouteTransaction::Solana {
            transaction,
            lookups: vec![],
        },
    };
    lock.uniswap_quotes.insert(
        "native-quote".into(),
        crate::uniswap::UniswapQuote {
            api: Some(api),
            destination_network: "solana".into(),
            relay: None,
            route: vec![],
            id: "native-quote".into(),
            network: "solana".into(),
            token_in: input,
            token_out: output,
            sender: signer,
            amount_base_units: "1000000".into(),
            quoted_output: "2000000".into(),
            minimum_received: "1990000".into(),
            slippage_bps: 50,
            pool_fee: None,
            deadline: crate::uniswap::now() + 1200,
            approval_required: false,
            approval_max_fee: None,
            swap_max_fee: Some("5000".into()),
            input_symbol: "IN".into(),
            output_symbol: "OUT".into(),
            input_decimals: 6,
            output_decimals: 6,
        },
    );
    drop(lock);
    let id = crate::uniswap::create_swap_operation(&state, "native-quote")
        .unwrap()
        .operation_id;
    (directory, state, id)
}
fn setup_jupiter() -> (std::path::PathBuf, Arc<Mutex<AppState>>, String) {
    let (directory, state, id) = setup();
    {
        let mut lock = state.lock().unwrap();
        let operation = &mut lock.wallet.as_mut().unwrap().operations[0];
        let swap = operation.swap.as_mut().unwrap();
        let api = swap.api.as_mut().unwrap();
        let RouteTransaction::Solana { transaction, .. } = &mut api.transaction else {
            unreachable!()
        };
        let mut tx = encoding::decode(transaction).unwrap();
        let VersionedMessage::Legacy(message) = tx.message else {
            unreachable!()
        };
        tx.message = VersionedMessage::V0(solana_message::v0::Message {
            header: message.header,
            account_keys: message.account_keys,
            recent_blockhash: message.recent_blockhash,
            instructions: message.instructions,
            address_table_lookups: vec![],
        });
        *transaction = STANDARD.encode(wincode::serialize(&tx).unwrap());
        api.provider = RouteProvider::Jupiter;
        api.request_id = "direct-jupiter".into();
        swap.deadline = crate::uniswap::now() + 60;
        api.jupiter = Some(crate::jupiter::JupiterTerms {
            order: crate::providers::jupiter::JupiterOrder {
                request_id: api.request_id.clone(),
                router: "metis".into(),
                transaction_base64: transaction.clone(),
                quoted_output_base_units: swap.quoted_output.clone(),
                minimum_output_base_units: swap.minimum_received.clone(),
                raw_response: json!({"gasless":false,"feeBps":0,"lastValidBlockHeight":"100"}),
            },
            message_hash: {
                use sha2::{Digest, Sha256};
                hex::encode(Sha256::digest(tx.message.serialize()))
            },
            last_valid_height: 100,
            deadline: swap.deadline,
        });
    }
    (directory, state, id)
}

fn operation(state: &Mutex<AppState>, id: &str) -> Operation {
    state
        .lock()
        .unwrap()
        .wallet
        .as_ref()
        .unwrap()
        .operations
        .iter()
        .find(|o| o.id == id)
        .unwrap()
        .clone()
}

#[test]
fn expires_only_after_history_and_finalized_height_prove_non_inclusion() {
    let (directory, state, id) = setup();
    let provider = MockRpc::default();
    let prepared = runtime().block_on(prepare(&state, &provider, &id)).unwrap();
    assert!(!crate::uniswap::terminal(&operation(&state, &id)));
    provider.final_height.store(101, Ordering::SeqCst);
    runtime().block_on(sync(&state, &provider, &id)).unwrap();
    assert!(expired(&operation(&state, &id)));
    assert!(
        runtime()
            .block_on(submit(&state, &provider, &id, &prepared.tx_hash))
            .is_err()
    );
    assert!(provider.sent.lock().unwrap().is_empty());
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn includes_missing_token_account_rent_in_reviewed_and_persisted_budget() {
    use solana_instruction::{AccountMeta, Instruction};
    let (directory, state, id) = setup();
    let original = operation(&state, &id);
    let api = original.swap.as_ref().unwrap().api.as_ref().unwrap();
    let RouteTransaction::Solana { transaction, .. } = &api.transaction else {
        unreachable!()
    };
    let tx = encoding::decode(transaction).unwrap();
    let keys = tx.message.static_account_keys();
    let jupiter = &tx.message.instructions()[0];
    let sender = key(&original.sender).unwrap();
    let output = original.destination_asset.token_address.as_deref().unwrap();
    let create_ata = Instruction {
        program_id: key("ATokenGPvbdGVxr1b2hvZbsiqW5xWH25efTNsLJA8knL").unwrap(),
        accounts: vec![
            AccountMeta::new(sender, true),
            AccountMeta::new(
                encoding::associated(&original.sender, output).unwrap(),
                false,
            ),
            AccountMeta::new_readonly(sender, false),
            AccountMeta::new_readonly(key(output).unwrap(), false),
            AccountMeta::new_readonly(key(encoding::NATIVE).unwrap(), false),
            AccountMeta::new_readonly(
                key("TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA").unwrap(),
                false,
            ),
        ],
        data: vec![1],
    };
    let swap = Instruction {
        program_id: keys[usize::from(jupiter.program_id_index)],
        accounts: jupiter
            .accounts
            .iter()
            .map(|i| {
                let account = keys[usize::from(*i)];
                AccountMeta::new(account, account == sender)
            })
            .collect(),
        data: jupiter.data.clone(),
    };
    let message = solana_message::Message::new(&[create_ata, swap], Some(&sender));
    let unsigned = VersionedTransaction {
        signatures: vec![Default::default()],
        message: VersionedMessage::Legacy(message),
    };
    {
        let mut guard = state.lock().unwrap();
        let saved = guard
            .wallet
            .as_mut()
            .unwrap()
            .operations
            .iter_mut()
            .find(|o| o.id == id)
            .unwrap();
        let RouteTransaction::Solana { transaction, .. } = &mut saved
            .swap
            .as_mut()
            .unwrap()
            .api
            .as_mut()
            .unwrap()
            .transaction
        else {
            unreachable!()
        };
        *transaction = STANDARD.encode(wincode::serialize(&unsigned).unwrap());
    }
    let rpc = MockRpc::default();
    let prepared = runtime().block_on(prepare(&state, &rpc, &id)).unwrap();
    assert_eq!(prepared.max_native_fee, "2044280");
    let saved = operation(&state, &id);
    let context = saved.attempts[0].solana_context.as_ref().unwrap();
    assert_eq!(context.fee_lamports, 5000);
    assert_eq!(context.rent_lamports, 2_039_280);
    assert!(rpc.sent.lock().unwrap().is_empty());
    std::fs::remove_dir_all(directory).unwrap();
}
#[test]
fn jupiter_expiry_requires_invalid_finalized_blockhash_and_fresh_history() {
    let (directory, state, id) = setup_jupiter();
    let rpc = MockRpc::default();
    runtime()
        .block_on(crate::jupiter::prepare(&state, &rpc, &id))
        .unwrap();
    rpc.final_height.store(101, Ordering::SeqCst);
    rpc.still_valid_confirmed.store(true, Ordering::SeqCst);
    runtime()
        .block_on(crate::jupiter::sync(&state, &rpc, &id))
        .unwrap();
    assert!(!expired(&operation(&state, &id)));
    rpc.still_valid_confirmed.store(false, Ordering::SeqCst);
    runtime()
        .block_on(crate::jupiter::sync(&state, &rpc, &id))
        .unwrap();
    assert!(expired(&operation(&state, &id)));
    assert!(rpc.sent.lock().unwrap().is_empty());
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn jupiter_failed_save_prevents_execution_and_expired_quotes_prevent_signing() {
    for expiry in [false, true] {
        let (directory, state, id) = setup_jupiter();
        let rpc = MockRpc::default();
        if expiry {
            let mut lock = state.lock().unwrap();
            let swap = lock.wallet.as_mut().unwrap().operations[0]
                .swap
                .as_mut()
                .unwrap();
            swap.deadline = 1;
            swap.api
                .as_mut()
                .unwrap()
                .jupiter
                .as_mut()
                .unwrap()
                .deadline = 1;
            drop(lock);
            assert!(
                runtime()
                    .block_on(crate::jupiter::prepare(&state, &rpc, &id))
                    .is_err()
            );
            assert!(operation(&state, &id).attempts.is_empty());
        } else {
            let prepared = runtime()
                .block_on(crate::jupiter::prepare(&state, &rpc, &id))
                .unwrap();
            state.lock().unwrap().storage_path = directory.clone();
            assert!(
                runtime()
                    .block_on(crate::jupiter::submit(&state, &rpc, &id, &prepared.tx_hash))
                    .is_err()
            );
            assert_eq!(
                operation(&state, &id).attempts[0].status,
                TransactionStatus::Signed
            );
        }
        assert!(rpc.sent.lock().unwrap().is_empty());
        std::fs::remove_dir_all(directory).unwrap();
    }
}
#[test]
fn jupiter_lost_response_recovers_saved_identity_after_restart_without_reexecution() {
    let (directory, state, id) = setup_jupiter();
    let password = "jupiter-restart-test";
    let (key, salt) = crate::storage::derive_storage_key(password, Some(&[2; 16])).unwrap();
    {
        let mut lock = state.lock().unwrap();
        lock.encryption_key = Some(key);
        lock.storage_salt = Some(salt);
    }

    let rpc = MockRpc::default();
    rpc.fail_send.store(true, Ordering::SeqCst);
    rpc.blockhash_seed.store(99, Ordering::SeqCst);
    let prepared = runtime()
        .block_on(crate::jupiter::prepare(&state, &rpc, &id))
        .unwrap();
    let saved = operation(&state, &id);
    let raw = saved.attempts[0].raw_tx.clone().unwrap();
    assert_eq!(
        encoding::decode(&raw)
            .unwrap()
            .message
            .recent_blockhash()
            .to_string(),
        solana_hash::Hash::from([7; 32]).to_string()
    );
    let before = state.clone();
    *rpc.before_send.lock().unwrap() = Some(Box::new(move || {
        assert_eq!(
            operation(&before, &id).attempts[0].status,
            TransactionStatus::SubmissionUnknown
        );
    }));
    let id = saved.id.clone();
    runtime()
        .block_on(crate::jupiter::submit(&state, &rpc, &id, &prepared.tx_hash))
        .unwrap();
    assert_eq!(
        operation(&state, &id).attempts[0].status,
        TransactionStatus::SubmissionUnknown
    );
    let stored = crate::storage::read_stored_wallet(&directory.join("wallet.json"))
        .unwrap()
        .unwrap();
    assert_eq!(stored.version, 17);
    let decrypted = crate::storage::decrypt_wallet(&stored, password).unwrap();
    let (wallet, key, salt) = decrypted.into_parts();
    assert_eq!(wallet.operations[0], operation(&state, &id));
    let mut restarted = AppState::from_storage(directory.join("wallet.json"));
    restarted.wallet = Some(wallet);
    restarted.encryption_key = Some(key);
    restarted.storage_salt = Some(salt);
    restarted.wallet_generation = 17;
    restarted.locked = false;
    let state = Arc::new(Mutex::new(restarted));
    let mut recovered = operation(&state, &id);
    runtime()
        .block_on(crate::solana_delivery::reconcile(&mut recovered, &rpc))
        .unwrap();
    assert!(crate::uniswap::local_swap_confirmed(&recovered));
    runtime()
        .block_on(crate::jupiter::sync(&state, &rpc, &id))
        .unwrap();
    runtime()
        .block_on(crate::jupiter::submit(&state, &rpc, &id, &prepared.tx_hash))
        .unwrap();
    assert_eq!(rpc.sent.lock().unwrap().as_slice(), &[raw]);
    std::fs::remove_dir_all(directory).unwrap();
}
#[test]
fn jupiter_platform_fees_retain_total_input_net_minimum_and_recovery() {
    for from_input in [false, true] {
        for embedded in [false, true] {
            let (directory, state, id) = setup_jupiter();
            let rpc = MockRpc::default();
            {
                let mut lock = state.lock().unwrap();
                let operation = &mut lock.wallet.as_mut().unwrap().operations[0];
                let request = crate::providers::jupiter::OrderRequest {
                    taker: operation.sender.clone(),
                    input_mint: operation.source_asset.token_address.clone().unwrap(),
                    output_mint: operation.destination_asset.token_address.clone().unwrap(),
                    amount_base_units: operation.amount_base_units.clone(),
                    slippage_bps: 50,
                };
                let swap = operation.swap.as_mut().unwrap();
                let api = swap.api.as_mut().unwrap();
                let terms = api.jupiter.as_mut().unwrap();
                crate::tx::jupiter::tests::add_fee(
                    &mut terms.order,
                    &request,
                    from_input,
                    embedded,
                );
                let checked =
                    crate::tx::jupiter::validate_order(&terms.order, &request, &[]).unwrap();
                *rpc.fee_account_mint.lock().unwrap() =
                    Some(checked.fee_token_accounts[0].1.clone());
                terms.message_hash = checked.message_hash;
                swap.quoted_output = terms.order.quoted_output_base_units.clone();
                swap.minimum_received = terms.order.minimum_output_base_units.clone();
                let RouteTransaction::Solana { transaction, .. } = &mut api.transaction else {
                    unreachable!()
                };
                *transaction = terms.order.transaction_base64.clone();
            }
            rpc.bad_fee_account.store(true, Ordering::SeqCst);
            assert!(
                runtime()
                    .block_on(crate::jupiter::prepare(&state, &rpc, &id))
                    .is_err()
            );
            assert!(operation(&state, &id).attempts.is_empty());
            rpc.bad_fee_account.store(false, Ordering::SeqCst);
            let prepared = runtime()
                .block_on(crate::jupiter::prepare(&state, &rpc, &id))
                .unwrap();
            let signed = operation(&state, &id).attempts[0].raw_tx.clone();
            rpc.bad_fee_account.store(true, Ordering::SeqCst);
            assert!(
                runtime()
                    .block_on(crate::jupiter::submit(&state, &rpc, &id, &prepared.tx_hash))
                    .is_err()
            );
            assert!(rpc.sent.lock().unwrap().is_empty());
            rpc.bad_fee_account.store(false, Ordering::SeqCst);
            rpc.fail_send.store(true, Ordering::SeqCst);
            runtime()
                .block_on(crate::jupiter::submit(&state, &rpc, &id, &prepared.tx_hash))
                .unwrap();
            runtime()
                .block_on(crate::jupiter::sync(&state, &rpc, &id))
                .unwrap();
            assert!(crate::uniswap::local_swap_confirmed(&operation(
                &state, &id
            )));
            assert_eq!(operation(&state, &id).attempts[0].raw_tx, signed);
            assert_eq!(rpc.sent.lock().unwrap().len(), 1);
            std::fs::remove_dir_all(directory).unwrap();
        }
    }
}

#[test]
fn jupiter_service_success_and_wrong_delivery_never_replace_chain_proof() {
    for report_only in [false, true] {
        let (directory, state, id) = setup_jupiter();
        let rpc = MockRpc::default();
        rpc.report_only.store(report_only, Ordering::SeqCst);
        rpc.bad_delivery.store(!report_only, Ordering::SeqCst);
        let prepared = runtime()
            .block_on(crate::jupiter::prepare(&state, &rpc, &id))
            .unwrap();
        runtime()
            .block_on(crate::jupiter::submit(&state, &rpc, &id, &prepared.tx_hash))
            .unwrap();
        runtime()
            .block_on(crate::jupiter::sync(&state, &rpc, &id))
            .unwrap();
        assert!(!crate::uniswap::local_swap_confirmed(&operation(
            &state, &id
        )));
        assert!(
            runtime()
                .block_on(crate::jupiter::submit(&state, &rpc, &id, &prepared.tx_hash))
                .is_err()
        );
        assert_eq!(rpc.sent.lock().unwrap().len(), 1);
        assert!(crate::uniswap::cancel(&state, &id).is_err());
        std::fs::remove_dir_all(directory).unwrap();
    }
}

#[test]
fn native_inclusion_allows_another_swap_but_never_reuses_an_existing_signature() {
    let (directory, state, id) = setup();
    let provider = MockRpc::default();
    let first = runtime().block_on(prepare(&state, &provider, &id)).unwrap();
    runtime()
        .block_on(submit(&state, &provider, &id, &first.tx_hash))
        .unwrap();
    runtime().block_on(sync(&state, &provider, &id)).unwrap();
    assert!(crate::uniswap::local_swap_confirmed(&operation(
        &state, &id
    )));
    {
        let mut guard = state.lock().unwrap();
        let mut quote = guard.uniswap_quotes.get("native-quote").unwrap().clone();
        quote.id = "next-native-quote".into();
        guard.uniswap_quotes.insert(quote.id.clone(), quote);
    }
    let next = crate::uniswap::create_swap_operation(&state, "next-native-quote")
        .unwrap()
        .operation_id;
    assert!(
        runtime()
            .block_on(prepare(&state, &provider, &next))
            .is_err()
    );
    assert!(operation(&state, &next).attempts.is_empty());
    provider.blockhash_seed.store(8, Ordering::SeqCst);
    let second = runtime()
        .block_on(prepare(&state, &provider, &next))
        .unwrap();
    assert_ne!(first.tx_hash, second.tx_hash);
    assert_eq!(provider.sent.lock().unwrap().len(), 1);
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn persists_native_bytes_before_broadcast_and_completes_on_inclusion_while_tracking_finality() {
    let (directory, state, id) = setup();
    let provider = MockRpc::default();
    let password = "native-swap-test";
    let (key, salt) = crate::storage::derive_storage_key(password, Some(&[2; 16])).unwrap();
    {
        let mut lock = state.lock().unwrap();
        lock.encryption_key = Some(key);
        lock.storage_salt = Some(salt);
    }
    let prepared = runtime().block_on(prepare(&state, &provider, &id)).unwrap();
    let saved = operation(&state, &id);
    assert!(saved.attempts[0].evm_context.is_none());
    assert!(saved.swap.as_ref().unwrap().chain_id.is_none());
    let stored = crate::storage::read_stored_wallet(&directory.join("wallet.json"))
        .unwrap()
        .unwrap();
    assert_eq!(stored.version, 17);
    let decrypted = crate::storage::decrypt_wallet(&stored, password).unwrap();
    assert_eq!(decrypted.wallet().operations[0], saved);
    let before = state.clone();
    *provider.before_send.lock().unwrap() = Some(Box::new(move || {
        let lock = before.lock().unwrap();
        let attempt = &lock.wallet.as_ref().unwrap().operations[0].attempts[0];
        assert_eq!(attempt.status, TransactionStatus::SubmissionUnknown);
        let stored = crate::storage::read_stored_wallet(&lock.storage_path)
            .unwrap()
            .unwrap();
        let decrypted = crate::storage::decrypt_wallet(&stored, password).unwrap();
        assert_eq!(
            decrypted.wallet().operations[0].attempts[0].status,
            TransactionStatus::SubmissionUnknown
        );
    }));
    runtime()
        .block_on(submit(&state, &provider, &id, &prepared.tx_hash))
        .unwrap();
    runtime().block_on(sync(&state, &provider, &id)).unwrap();
    assert!(crate::uniswap::terminal(&operation(&state, &id)));
    let view = crate::uniswap::get_state(&state)
        .unwrap()
        .operations
        .remove(0);
    assert_eq!(view.stage, crate::uniswap::SwapStage::Done);
    assert!(view.needs_sync);
    assert_eq!(operation(&state, &id).step, OperationStep::Send);
    assert_eq!(
        crate::uniswap::get_state(&state).unwrap().operations[0]
            .progress
            .title,
        "Swap complete"
    );
    provider.finalized.store(true, Ordering::SeqCst);
    runtime().block_on(sync(&state, &provider, &id)).unwrap();
    assert_eq!(operation(&state, &id).step, OperationStep::Completed);
    assert_eq!(provider.sent.lock().unwrap().len(), 1);
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn rejects_wrong_genesis_simulation_failure_and_stale_snapshots_without_signing() {
    for failure in 0..3 {
        let (directory, state, id) = setup();
        let provider = MockRpc::default();
        match failure {
            0 => provider.bad_genesis.store(true, Ordering::SeqCst),
            1 => provider.simulation_error.store(true, Ordering::SeqCst),
            _ => state
                .lock()
                .unwrap()
                .wallet
                .as_mut()
                .unwrap()
                .addresses
                .insert(
                    "solana".into(),
                    encoding::key(encoding::JUPITER).unwrap().to_string(),
                )
                .map(|_| ())
                .unwrap(),
        }
        assert!(runtime().block_on(prepare(&state, &provider, &id)).is_err());
        assert!(operation(&state, &id).attempts.is_empty());
        assert!(provider.sent.lock().unwrap().is_empty());
        std::fs::remove_dir_all(directory).unwrap();
    }
}

#[test]
fn stale_or_late_signature_observations_cannot_release_native_protection() {
    for late in [false, true] {
        let (directory, state, id) = setup();
        let provider = MockRpc::default();
        runtime().block_on(prepare(&state, &provider, &id)).unwrap();
        provider.final_height.store(101, Ordering::SeqCst);
        if late {
            *provider.landed_raw.lock().unwrap() =
                operation(&state, &id).attempts[0].raw_tx.clone();
            provider.appear_at_expiry.store(true, Ordering::SeqCst);
        } else {
            provider.status_slot.store(1, Ordering::SeqCst);
        }
        runtime().block_on(sync(&state, &provider, &id)).unwrap();
        assert!(!expired(&operation(&state, &id)));
        assert_eq!(crate::uniswap::terminal(&operation(&state, &id)), late);
        assert!(provider.sent.lock().unwrap().is_empty());
        std::fs::remove_dir_all(directory).unwrap();
    }
}

#[test]
fn token2022_all_providers_preserve_bytes_and_require_net_delivery_through_restart() {
    let password = "Token-2022 recovery fixture 42!";
    let (key, salt) = crate::storage::derive_storage_key(password, Some(&[2; 16])).unwrap();
    for provider in [
        RouteProvider::Jupiter,
        RouteProvider::Lifi,
        RouteProvider::Relay,
    ] {
        for shared in [false, true] {
            let (directory, state, id, rpc) = token2022_setup(provider.clone(), shared);
            {
                let mut guard = state.lock().unwrap();
                guard.encryption_key = Some(key);
                guard.storage_salt = Some(salt.clone());
                guard.wallet.as_mut().unwrap().wallet_password_hash =
                    crate::activity::hash_secret(password);
            }
            rpc.fail_send.store(true, Ordering::SeqCst);
            let prepared = runtime().block_on(prepare(&state, &rpc, &id)).unwrap();
            let saved = operation(&state, &id);
            assert!(
                saved
                    .swap
                    .as_ref()
                    .unwrap()
                    .api
                    .as_ref()
                    .unwrap()
                    .solana_tokens
                    .is_some()
            );
            runtime()
                .block_on(submit(&state, &rpc, &id, &prepared.tx_hash))
                .unwrap();
            assert_eq!(
                operation(&state, &id).attempts[0].status,
                TransactionStatus::SubmissionUnknown
            );
            let stored = crate::storage::read_stored_wallet(&directory.join("wallet.json"))
                .unwrap()
                .unwrap();
            assert_eq!(stored.version, 17);
            let decrypted = crate::storage::decrypt_wallet(&stored, password).unwrap();
            let mut recovered = decrypted
                .wallet()
                .operations
                .iter()
                .find(|operation| operation.id == id)
                .unwrap()
                .clone();
            assert_eq!(recovered, operation(&state, &id));
            rpc.bad_delivery.store(true, Ordering::SeqCst);
            runtime()
                .block_on(crate::solana_delivery::reconcile(&mut recovered, &rpc))
                .unwrap();
            assert!(!crate::uniswap::local_swap_confirmed(&recovered));
            assert!(
                recovered.attempts[0]
                    .error
                    .as_ref()
                    .unwrap()
                    .contains("minimum delivery")
            );
            rpc.bad_delivery.store(false, Ordering::SeqCst);
            runtime()
                .block_on(crate::solana_delivery::reconcile(&mut recovered, &rpc))
                .unwrap();
            assert!(crate::uniswap::local_swap_confirmed(&recovered));
            runtime().block_on(sync(&state, &rpc, &id)).unwrap();
            let stored = crate::storage::read_stored_wallet(&directory.join("wallet.json"))
                .unwrap()
                .unwrap();
            let decrypted = crate::storage::decrypt_wallet(&stored, password).unwrap();
            let restored = decrypted
                .wallet()
                .operations
                .iter()
                .find(|operation| operation.id == id)
                .unwrap()
                .clone();
            assert_eq!(
                restored
                    .swap
                    .as_ref()
                    .unwrap()
                    .api
                    .as_ref()
                    .unwrap()
                    .delivery,
                recovered
                    .swap
                    .as_ref()
                    .unwrap()
                    .api
                    .as_ref()
                    .unwrap()
                    .delivery
            );
            assert!(crate::solana_delivery::verified(&restored));
            assert_eq!(restored.attempts[0].raw_tx, saved.attempts[0].raw_tx);
            assert_eq!(rpc.sent.lock().unwrap().len(), 1);
            let mut legacy = restored.clone();
            legacy.swap.as_mut().unwrap().api.as_mut().unwrap().delivery = None;
            assert!(!crate::uniswap::local_swap_confirmed(&legacy));
            rpc.bad_delivery.store(true, Ordering::SeqCst);
            runtime()
                .block_on(crate::solana_delivery::reconcile(&mut legacy, &rpc))
                .unwrap();
            assert!(!crate::uniswap::local_swap_confirmed(&legacy));
            std::fs::remove_dir_all(directory).unwrap();
        }
    }
}

fn token2022_setup(
    provider: RouteProvider,
    shared: bool,
) -> (std::path::PathBuf, Arc<Mutex<AppState>>, String, MockRpc) {
    use crate::solana_tokens::tests::{extend, holding_bytes, mint_bytes, value};
    use spl_token_2022_interface::extension::ExtensionType;
    let (directory, state, id) = if provider == RouteProvider::Jupiter {
        setup_jupiter()
    } else {
        setup()
    };
    let sender = operation(&state, &id).sender;
    let (raw, tokens) = encoding::tests::token2022_fixture(&sender, shared);
    {
        let mut lock = state.lock().unwrap();
        let api = lock.wallet.as_mut().unwrap().operations[0]
            .swap
            .as_mut()
            .unwrap()
            .api
            .as_mut()
            .unwrap();
        api.provider = provider;
        api.solana_tokens = Some(tokens.clone());
        api.transaction = RouteTransaction::Solana {
            transaction: raw.clone(),
            lookups: vec![],
        };
        if let Some(jupiter) = &mut api.jupiter {
            jupiter.order.transaction_base64 = raw;
            jupiter.message_hash = hex::encode(sha2::Sha256::digest(
                encoding::decode(&jupiter.order.transaction_base64)
                    .unwrap()
                    .message
                    .serialize(),
            ));
        }
    }
    let rpc = MockRpc::default();
    for token in [&tokens.input, &tokens.output] {
        let mut mint = mint_bytes(6);
        let mut fee = vec![0; 108];
        fee[80..88].copy_from_slice(&1000u64.to_le_bytes());
        fee[88..90].copy_from_slice(&100u16.to_le_bytes());
        fee[90..98].copy_from_slice(&5u64.to_le_bytes());
        fee[98..106].copy_from_slice(&2000u64.to_le_bytes());
        fee[106..108].copy_from_slice(&200u16.to_le_bytes());
        extend(&mut mint, 1, ExtensionType::TransferFeeConfig, &fee);
        rpc.accounts
            .lock()
            .unwrap()
            .insert(token.mint.clone(), value(&token.program, &mint));
    }
    let mut source = holding_bytes(
        key(&tokens.input.mint).unwrap().to_bytes(),
        key(&sender).unwrap().to_bytes(),
        1_000_000,
        false,
    );
    extend(
        &mut source,
        2,
        ExtensionType::TransferFeeAmount,
        &777u64.to_le_bytes(),
    );
    rpc.accounts.lock().unwrap().insert(
        tokens.input.associated(&sender).unwrap().to_string(),
        value(&tokens.input.program, &source),
    );
    (directory, state, id, rpc)
}

#[test]
fn token2022_changed_fee_epoch_program_or_frozen_account_blocks_signing_and_submission() {
    for change in 0..3 {
        let (directory, state, id, rpc) = token2022_setup(RouteProvider::Lifi, false);
        let prepared = runtime().block_on(prepare(&state, &rpc, &id)).unwrap();
        let terms = operation(&state, &id)
            .swap
            .unwrap()
            .api
            .unwrap()
            .solana_tokens
            .unwrap();
        match change {
            0 => rpc.epoch.store(5, Ordering::SeqCst),
            1 => {
                rpc.accounts
                    .lock()
                    .unwrap()
                    .get_mut(&terms.input.mint)
                    .unwrap()["owner"] = json!(crate::solana_tokens::CLASSIC);
            }
            _ => {
                use base64::Engine;
                let sender = operation(&state, &id).sender;
                let address = terms.input.associated(&sender).unwrap().to_string();
                let mut accounts = rpc.accounts.lock().unwrap();
                let source = accounts.get_mut(&address).unwrap();
                let mut bytes = STANDARD
                    .decode(source["data"][0].as_str().unwrap())
                    .unwrap();
                bytes[108] = 2;
                source["data"][0] = json!(STANDARD.encode(bytes));
            }
        }
        assert!(
            runtime()
                .block_on(submit(&state, &rpc, &id, &prepared.tx_hash))
                .is_err()
        );
        assert!(rpc.sent.lock().unwrap().is_empty());
        assert_eq!(
            operation(&state, &id).attempts[0].status,
            TransactionStatus::Signed
        );
        std::fs::remove_dir_all(directory).unwrap();
    }
}

#[test]
fn token2022_delivery_rejects_wrong_identity_missing_program_and_gross_only_evidence() {
    let (directory, state, id, rpc) = token2022_setup(RouteProvider::Relay, false);
    let prepared = runtime().block_on(prepare(&state, &rpc, &id)).unwrap();
    runtime()
        .block_on(submit(&state, &rpc, &id, &prepared.tx_hash))
        .unwrap();
    let original = operation(&state, &id);
    let proof = runtime()
        .block_on(rpc.swap_rpc("getTransaction", json!([])))
        .unwrap();
    crate::solana_delivery::verify_delivery(&original, &prepared.tx_hash, &proof, Some(42))
        .unwrap();
    for change in 0..7 {
        let mut changed = proof.clone();
        match change {
            0 => {
                changed["meta"]["postTokenBalances"][0]["programId"] =
                    json!(crate::solana_tokens::CLASSIC)
            }
            1 => {
                changed["meta"]["postTokenBalances"][0]
                    .as_object_mut()
                    .unwrap()
                    .remove("programId");
            }
            2 => changed["meta"]["postTokenBalances"][0]["owner"] = json!(encoding::JUPITER),
            3 => changed["meta"]["postTokenBalances"][0]["uiTokenAmount"]["decimals"] = json!(9),
            4 => {
                let mut before = changed["meta"]["postTokenBalances"][0].clone();
                before["uiTokenAmount"]["amount"] = json!("1000000");
                changed["meta"]["preTokenBalances"] = json!([before]);
            }
            5 => changed["slot"] = json!(43),
            _ => {
                let index = changed["meta"]["postTokenBalances"][0]["accountIndex"]
                    .as_u64()
                    .unwrap() as usize;
                changed["meta"]["preBalances"][index] = json!(1);
            }
        }
        assert!(
            crate::solana_delivery::verify_delivery(
                &original,
                &prepared.tx_hash,
                &changed,
                Some(42)
            )
            .is_err(),
            "change {change}"
        );
    }
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn token2022_legacy_finalized_status_requires_delivery_and_reorg_clears_completion() {
    let (directory, state, id, rpc) = token2022_setup(RouteProvider::Lifi, false);
    let prepared = runtime().block_on(prepare(&state, &rpc, &id)).unwrap();
    runtime()
        .block_on(submit(&state, &rpc, &id, &prepared.tx_hash))
        .unwrap();
    let mut next = operation(&state, &id);
    rpc.finalized.store(true, Ordering::SeqCst);
    runtime()
        .block_on(crate::solana_delivery::reconcile(&mut next, &rpc))
        .unwrap();
    assert!(crate::uniswap::terminal(&next));
    next.swap.as_mut().unwrap().api.as_mut().unwrap().delivery = None;
    assert!(!crate::uniswap::terminal(&next));
    assert_eq!(
        crate::uniswap::swap_activity(&next).unwrap().status,
        "pending"
    );
    rpc.bad_delivery.store(true, Ordering::SeqCst);
    runtime()
        .block_on(crate::solana_delivery::reconcile(&mut next, &rpc))
        .unwrap();
    assert_eq!(next.step, OperationStep::Send);
    assert!(!crate::uniswap::terminal(&next));
    assert_eq!(
        next.attempts[0].tx_status.as_ref().unwrap().finality,
        crate::tx::tx_status::Finality::Finalized
    );
    // A separate included snapshot remains subject to reorganization detection.
    next.attempts[0].tx_status.as_mut().unwrap().finality =
        crate::tx::tx_status::Finality::Included;
    next.attempts[0].status = TransactionStatus::Submitted;
    rpc.bad_delivery.store(false, Ordering::SeqCst);
    rpc.finalized.store(false, Ordering::SeqCst);
    runtime()
        .block_on(crate::solana_delivery::reconcile(&mut next, &rpc))
        .unwrap();
    assert!(crate::uniswap::local_swap_confirmed(&next));
    rpc.submitted.store(false, Ordering::SeqCst);
    runtime()
        .block_on(crate::solana_delivery::reconcile(&mut next, &rpc))
        .unwrap();
    assert!(!crate::uniswap::local_swap_confirmed(&next));
    assert_eq!(
        crate::uniswap::swap_activity(&next).unwrap().status,
        "pending"
    );
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn uncertain_native_broadcast_reconciles_without_resigning_or_resending() {
    let (directory, state, id) = setup();
    let provider = MockRpc::default();
    provider.fail_send.store(true, Ordering::SeqCst);
    let prepared = runtime().block_on(prepare(&state, &provider, &id)).unwrap();
    runtime()
        .block_on(submit(&state, &provider, &id, &prepared.tx_hash))
        .unwrap();
    assert_eq!(
        operation(&state, &id).attempts[0].status,
        TransactionStatus::SubmissionUnknown
    );
    let raw = operation(&state, &id).attempts[0].raw_tx.clone();
    runtime()
        .block_on(submit(&state, &provider, &id, &prepared.tx_hash))
        .unwrap();
    assert_eq!(provider.sent.lock().unwrap().len(), 1);
    assert_eq!(operation(&state, &id).attempts[0].raw_tx, raw);
    assert!(crate::uniswap::cancel(&state, &id).is_err());
    std::fs::remove_dir_all(directory).unwrap();
}
