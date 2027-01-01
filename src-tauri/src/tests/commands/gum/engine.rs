use super::*;
use crate::{
    dto::{FiatCurrency, Wallet},
    providers::evm::EvmFeeEstimate,
    storage::{decrypt_wallet, derive_storage_key, read_stored_wallet},
    tx::tx_status::Finality,
};
use std::collections::HashMap;

const MNEMONIC: &str = "test test test test test test test test test test test junk";
const PASSED: Execution = Execution::Succeeded;

#[derive(Default)]
struct Network {
    order: Value,
    fee: u128,
    execution: Option<Execution>,
    broadcast_error: bool,
    report_error: bool,
    /// TRON transaction handed out only after the first poll.
    late_transaction: Option<Value>,
    /// Applied to the order once its first step is reported.
    tamper: Option<(&'static str, Value)>,
    sent: Vec<String>,
    reports: Vec<(u64, Value)>,
    previews: usize,
    /// Earlier steps given to each preview, and whether they landed.
    signed: Vec<Vec<(u64, bool)>>,
}

struct Mock(Mutex<Network>);

impl Provider for Mock {
    async fn order(&self, _: &str) -> Result<Value, String> {
        let mut network = self.0.lock().unwrap();
        let order = network.order.clone();
        if let Some(transaction) = network.late_transaction.take() {
            network.order["steps"][0]["transaction"] = transaction;
        }
        Ok(order)
    }
    async fn report(&self, _: &str, n: u64, body: &Value) -> Result<Value, String> {
        let mut network = self.0.lock().unwrap();
        network.reports.push((n, body.clone()));
        if network.report_error {
            return Err("unreachable".into());
        }
        network.order["status"] = json!("executing");
        network.order["steps"][n as usize - 1]["status"] = json!("done");
        if let Some((pointer, value)) = network.tamper.take() {
            *network.order.pointer_mut(pointer).unwrap() = value;
        }
        Ok(network.order.clone())
    }
    async fn preflight(
        &self,
        _: &Transfer,
        signed: &[super::super::provider::Signed<'_>],
        steps: &[&Step],
    ) -> Result<Preflight, String> {
        let mut network = self.0.lock().unwrap();
        let earlier = signed
            .iter()
            .map(|step| (step.step.n, step.landed.is_some()));
        network.signed.push(earlier.collect());
        network.previews += 1;
        Ok(Preflight {
            fee: network.fee,
            total: network.fee * steps.len() as u128,
            deferred: false,
            next: match steps[0].action {
                Action::Evm { .. } => Authorization::Evm {
                    nonce: 5 + network.sent.len() as u64,
                    gas_limit: 21_000,
                    fees: EvmFeeEstimate {
                        max_priority_fee_per_gas: 1,
                        max_fee_per_gas: 2,
                    },
                },
                _ => Authorization::Fixed,
            },
        })
    }
    async fn broadcast(&self, network: &str, raw: &str) -> Result<String, String> {
        let mut state = self.0.lock().unwrap();
        state.sent.push(raw.to_owned());
        if state.broadcast_error {
            return Err("timed out".into());
        }
        if network == "solana" {
            return Ok(crate::tx::swap_solana::decode(raw).unwrap().signatures[0].to_string());
        }
        use sha3::{Digest, Keccak256};
        let bytes = hex::decode(raw.trim_start_matches("0x")).unwrap();
        Ok(format!("0x{}", hex::encode(Keccak256::digest(bytes))))
    }
    async fn inclusion(&self, _: &str, _: &str) -> Result<Option<TxStatus>, String> {
        let execution = self.0.lock().unwrap().execution.clone();
        Ok(execution.map(|execution| TxStatus::new(execution, Finality::Included)))
    }
    async fn pause(&self) {}
}

fn block<T>(future: impl Future<Output = T>) -> T {
    tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap()
        .block_on(future)
}

fn state(name: &str) -> Mutex<AppState> {
    let directory = std::env::temp_dir().join(format!(
        "vaultforge-gum-{name}-{}",
        crate::activity::random_hex(8)
    ));
    std::fs::create_dir_all(&directory).unwrap();
    let mut state = AppState::from_storage(directory.join("wallet.json"));
    let networks = ["ethereum", "base", "solana", "tron", "bitcoin"];
    state.wallet = Some(Wallet {
        name: "GUM fixture".into(),
        mnemonic: MNEMONIC.into(),
        bip39_passphrase: String::new(),
        created_at: "2026-12-01T00:00:00Z".into(),
        addresses: crate::derivation::derive_addresses_from_mnemonic_filtered(
            MNEMONIC, "", &networks,
        )
        .unwrap()
        .into_iter()
        .collect::<HashMap<_, _>>(),
        wallet_password_hash: "test hash".into(),
        fiat_currency: FiatCurrency::Usd,
        usd_exchange_rate: 1.0,
        assets: vec![],
        activity: vec![],
        operations: vec![],
        enabled_networks: networks.map(String::from).to_vec(),
        auto_lock_timeout_secs: Some(60),
        use_crypto_symbols: false,
        hide_below_usd: crate::dto::default_hide_below_usd(),
        group_assets_by_chain: false,
        contacts: Vec::new(),
        skip_contact_delete_confirmation: false,
    });
    state.encryption_key = Some([7; 32]);
    state.storage_salt = Some(vec![1; 16]);
    state.wallet_generation = 3;
    state.locked = false;
    Mutex::new(state)
}

fn address(state: &Mutex<AppState>, key: &str) -> String {
    state.lock().unwrap().wallet.as_ref().unwrap().addresses[key].clone()
}

/// A reviewed order from `network` to ETH on Base, not yet saved.
fn start(
    state: &Mutex<AppState>,
    network: &str,
    token: Option<&str>,
    amount: u128,
    steps: Value,
    deposit: Option<&str>,
) -> (Operation, Mock) {
    let (chain, key) = match network {
        "ethereum" => ("evm:1", "evm"),
        "solana" => ("solana:mainnet", "solana"),
        "tron" => ("tron:mainnet", "tron"),
        _ => ("bitcoin:mainnet", "bitcoin"),
    };
    let sender = address(state, key);
    let mut order = json!({"id":"order-1","quoteId":"q","status":"awaiting_signature",
        "from":{"chain":chain,"token":token.unwrap_or("native"),"decimals":6},
        "to":{"chain":"evm:8453","token":"native","decimals":18},
        "amountIn":amount.to_string(),"minAmountOut":"1","sender":sender,
        "recipient":address(state, "evm"),"expiresAt":super::super::now() + 60_000,"steps":steps});
    if let Some(deposit) = deposit {
        order["deposit"] = json!({"address":deposit});
    }
    let mock = Mock(Mutex::new(Network {
        order: order.clone(),
        fee: 10,
        execution: Some(PASSED),
        ..Default::default()
    }));
    order["networkFee"] = json!({"feeAmount":"20"});
    let mut operation = crate::operations::create_send_operation(
        crate::dto::AssetIdentity::new(network, token),
        sender,
        "recipient".into(),
        amount,
        "TEST".into(),
        "GUM order-1".into(),
    );
    operation.gum = Some(Funding {
        id: "order-1".into(),
        destination: "base".into(),
        order,
        verified: None,
        native_fee: "0".into(),
        spent: "0".into(),
        records: vec![],
    });
    (operation, mock)
}

const TOKEN: &str = "0x3333333333333333333333333333333333333333";
const ROUTER: &str = "0x2222222222222222222222222222222222222222";

fn token_swap(state: &Mutex<AppState>) -> (Operation, Mock) {
    let steps = json!([
        {"n":1,"kind":"evm-approve","status":"pending","chainId":1,"token":TOKEN,"spender":ROUTER,
            "amount":"100","data":format!("0x095ea7b3{:0>64}{:064x}", &ROUTER[2..], 100)},
        {"n":2,"kind":"evm","status":"pending","chainId":1,"to":ROUTER,"data":"0xdeadbeef",
            "value":"0","funding":true}
    ]);
    start(state, "ethereum", Some(TOKEN), 100, steps, None)
}

fn saved(state: &Mutex<AppState>) -> Option<Operation> {
    let guard = state.lock().unwrap();
    guard.wallet.as_ref().unwrap().operations.last().cloned()
}

fn go(
    state: &Mutex<AppState>,
    mock: &Mock,
    operation: Operation,
    stored: bool,
) -> Result<(), String> {
    block(run(state, mock, 3, operation, stored)).map(|_| ())
}

#[test]
fn approval_and_call_are_signed_in_order_and_saved() {
    let state = state("two-steps");
    let (key, salt) = derive_storage_key("test password", None).unwrap();
    {
        let mut guard = state.lock().unwrap();
        guard.encryption_key = Some(key);
        guard.storage_salt = Some(salt);
    }
    let (operation, mock) = token_swap(&state);
    go(&state, &mock, operation, false).unwrap();
    let network = mock.0.lock().unwrap();
    assert_eq!(
        (network.sent.len(), network.reports.len(), network.previews),
        (2, 2, 2)
    );
    let operation = saved(&state).unwrap();
    let steps: Vec<_> = operation.attempts.iter().map(|a| a.step).collect();
    assert_eq!(steps, [TransactionStep::Approval, TransactionStep::Send]);
    let nonces: Vec<_> = operation
        .attempts
        .iter()
        .map(|a| a.evm_context.as_ref().unwrap().nonce)
        .collect();
    assert_eq!(nonces, [5, 6]);
    let gum = operation.gum.as_ref().unwrap();
    assert!(gum.records.iter().all(|record| record.reported));
    assert_eq!(gum.spent, "20");
    let guard = state.lock().unwrap();
    let stored = read_stored_wallet(&guard.storage_path).unwrap().unwrap();
    let reloaded = decrypt_wallet(&stored, "test password").unwrap();
    assert_eq!(reloaded.wallet().operations, vec![operation]);
}

#[test]
fn bitcoin_reports_a_signed_psbt_without_broadcasting() {
    use base64::{Engine, engine::general_purpose::STANDARD};
    use bitcoin::{Amount, OutPoint, Transaction, TxIn, TxOut, hashes::Hash, psbt::Psbt};
    let state = state("bitcoin");
    // GUM may be quoted from any address of the wallet, here its third one.
    let sender = crate::derivation::BitcoinAccount::from_mnemonic(MNEMONIC, "")
        .unwrap()
        .derive_address(crate::derivation::BitcoinKeyOrigin::external(2))
        .unwrap()
        .address;
    let deposit = "bc1p5cyxnuxmeuwuvkwfem96lqzszd02n6xdcjrs20cac6yqjjwudpxqkedrcr";
    let script = |a: &str| {
        crate::address::bitcoin::parse_address(a)
            .unwrap()
            .script_pubkey()
    };
    let mut psbt = Psbt::from_unsigned_tx(Transaction {
        version: bitcoin::transaction::Version::TWO,
        lock_time: bitcoin::absolute::LockTime::ZERO,
        input: vec![TxIn {
            previous_output: OutPoint::new(bitcoin::Txid::all_zeros(), 1),
            sequence: bitcoin::Sequence::MAX,
            ..Default::default()
        }],
        output: vec![TxOut {
            value: Amount::from_sat(10_000),
            script_pubkey: script(deposit),
        }],
    })
    .unwrap();
    psbt.inputs[0].witness_utxo = Some(TxOut {
        value: Amount::from_sat(10_010),
        script_pubkey: script(&sender),
    });
    let steps = json!([{"n":1,"kind":"bitcoin","status":"pending","psbt":STANDARD.encode(psbt.serialize()),
        "to":deposit,"amount":"10000","fee":"10","funding":true}]);
    let (operation, mock) = start(&state, "bitcoin", None, 10_000, steps, Some(deposit));
    let (mut operation, mock) = (operation, mock);
    let foreign = "bc1qw508d6qejxtdg4y5r3zarvary0c5xw7kv8f3t4";
    for owner in [foreign, sender.as_str()] {
        operation.sender = owner.into();
        operation.gum.as_mut().unwrap().order["sender"] = json!(owner);
        mock.0.lock().unwrap().order["sender"] = json!(owner);
        if owner == foreign {
            assert!(go(&state, &mock, operation.clone(), false).is_err());
            assert!(mock.0.lock().unwrap().reports.is_empty());
        }
    }
    go(&state, &mock, operation, false).unwrap();
    let network = mock.0.lock().unwrap();
    assert!(network.sent.is_empty());
    let raw = network.reports[0].1["psbt"].as_str().unwrap();
    let signed = Psbt::deserialize(&STANDARD.decode(raw).unwrap()).unwrap();
    assert_eq!(signed.unsigned_tx, psbt.unsigned_tx);
    let (key, signature) = signed.inputs[0].partial_sigs.first_key_value().unwrap();
    let hash = bitcoin::sighash::SighashCache::new(&signed.unsigned_tx)
        .p2wpkh_signature_hash(
            0,
            &script(&sender),
            Amount::from_sat(10_010),
            bitcoin::EcdsaSighashType::All,
        )
        .unwrap();
    bitcoin::secp256k1::Secp256k1::verification_only()
        .verify_ecdsa(
            &bitcoin::secp256k1::Message::from_digest(hash.to_byte_array()),
            &signature.signature,
            &key.inner,
        )
        .unwrap();
}

#[test]
fn changed_steps_stop_the_order_before_the_next_signature() {
    for (pointer, value) in [
        (
            "/steps/1/to",
            json!("0x5555555555555555555555555555555555555555"),
        ),
        ("/steps/1/data", json!("0xdeadbeee")),
        ("/recipient", json!(ROUTER)),
        ("/minAmountOut", json!("0")),
        ("/to/token", json!(TOKEN)),
        ("/steps/0/status", json!("pending")),
    ] {
        let state = state("tampered");
        let (operation, mock) = token_swap(&state);
        mock.0.lock().unwrap().tamper = Some((pointer, value));
        assert!(go(&state, &mock, operation, false).is_err(), "{pointer}");
        assert_eq!(mock.0.lock().unwrap().sent.len(), 1, "{pointer}");
    }
}

#[test]
fn failed_approval_stops_the_order() {
    let state = state("failed-approval");
    let (operation, mock) = token_swap(&state);
    mock.0.lock().unwrap().execution = Some(Execution::Failed);
    let error = go(&state, &mock, operation, false).unwrap_err();
    assert!(error.contains("failed on chain"));
    assert_eq!(mock.0.lock().unwrap().sent.len(), 1);
    assert_eq!(
        saved(&state).unwrap().attempts[0].status,
        TransactionStatus::Failed
    );
}

#[test]
fn fees_above_the_review_and_expired_orders_sign_nothing() {
    let state = state("fees");
    let (operation, mock) = token_swap(&state);
    mock.0.lock().unwrap().fee = 21;
    assert!(go(&state, &mock, operation.clone(), false).is_err());
    mock.0.lock().unwrap().fee = 1;
    mock.0.lock().unwrap().order["expiresAt"] = json!(0);
    assert!(go(&state, &mock, operation, false).is_err());
    assert!(mock.0.lock().unwrap().sent.is_empty());
    assert!(saved(&state).is_none());
}

#[test]
fn interrupted_order_continues_without_signing_a_step_twice() {
    let state = state("resume");
    let (operation, mock) = token_swap(&state);
    mock.0.lock().unwrap().report_error = true;
    assert!(go(&state, &mock, operation.clone(), false).is_err());
    let interrupted = saved(&state).unwrap();
    assert_eq!(interrupted.attempts.len(), 1);
    // Starting the same order again is refused; continuing it is not.
    assert!(go(&state, &mock, operation, false).is_err());
    mock.0.lock().unwrap().report_error = false;
    go(&state, &mock, interrupted, true).unwrap();
    let network = mock.0.lock().unwrap();
    assert_eq!(network.sent.len(), 2);
    assert_eq!(network.reports[0], network.reports[1]);
}

#[test]
fn locked_wallets_sign_nothing() {
    let state = state("locked");
    let (operation, mock) = token_swap(&state);
    state.lock().unwrap().locked = true;
    assert!(go(&state, &mock, operation, false).is_err());
    assert!(mock.0.lock().unwrap().sent.is_empty());
}

fn solana_step(state: &Mutex<AppState>, data: u8) -> String {
    use base64::{Engine, engine::general_purpose::STANDARD};
    let key = crate::tx::swap_solana::key(&address(state, "solana")).unwrap();
    let instruction = solana_instruction::Instruction {
        program_id: crate::tx::swap_solana::key(crate::tx::swap_solana::JUPITER).unwrap(),
        accounts: vec![solana_instruction::AccountMeta::new(key, true)],
        data: vec![data],
    };
    let message =
        solana_message::v0::Message::try_compile(&key, &[instruction], &[], Default::default())
            .unwrap();
    let transaction = solana_transaction::versioned::VersionedTransaction {
        signatures: vec![Default::default()],
        message: solana_message::VersionedMessage::V0(message),
    };
    STANDARD.encode(wincode::serialize(&transaction).unwrap())
}

#[test]
fn solana_later_steps_are_checked_on_top_of_earlier_ones() {
    for (submit, landed) in [("broadcast", true), ("return", false)] {
        let state = state(submit);
        let step = |n: u8| json!({"n":n,"kind":"svm","status":"pending","submit":submit,"transaction":solana_step(&state, n)});
        let steps = json!([step(1), step(2), step(3)]);
        let (operation, mock) = start(&state, "solana", None, 100, steps, None);
        {
            let mut network = mock.0.lock().unwrap();
            network.fee = 5;
            network.execution = landed.then_some(PASSED);
        }
        go(&state, &mock, operation, false).unwrap();
        let network = mock.0.lock().unwrap();
        assert_eq!(
            network.signed,
            [vec![], vec![(1, landed)], vec![(1, landed), (2, landed)]]
        );
        assert_eq!(network.reports.len(), 3);
        assert_eq!(network.sent.len(), if landed { 3 } else { 0 });
    }
}

#[test]
fn solana_steps_broadcast_or_return_signed_bytes() {
    use base64::{Engine, engine::general_purpose::STANDARD};
    for submit in ["broadcast", "return"] {
        let state = state(submit);
        let sender = address(&state, "solana");
        let key = crate::tx::swap_solana::key(&sender).unwrap();
        let instruction = solana_instruction::Instruction {
            program_id: crate::tx::swap_solana::key(crate::tx::swap_solana::JUPITER).unwrap(),
            accounts: vec![solana_instruction::AccountMeta::new(key, true)],
            data: vec![1],
        };
        let message =
            solana_message::v0::Message::try_compile(&key, &[instruction], &[], Default::default())
                .unwrap();
        let transaction = solana_transaction::versioned::VersionedTransaction {
            signatures: vec![Default::default()],
            message: solana_message::VersionedMessage::V0(message),
        };
        let raw = STANDARD.encode(wincode::serialize(&transaction).unwrap());
        let steps =
            json!([{"n":1,"kind":"svm","status":"pending","submit":submit,"transaction":raw}]);
        let (operation, mock) = start(&state, "solana", None, 100, steps, None);
        go(&state, &mock, operation, false).unwrap();
        let network = mock.0.lock().unwrap();
        let operation = saved(&state).unwrap();
        let hash = &operation.attempts[0].tx_hash;
        let stored = operation.attempts[0].raw_tx.clone().unwrap();
        let signed = crate::tx::swap_solana::decode(&stored).unwrap();
        assert!(signed.signatures[0].verify(key.as_ref(), &signed.message.serialize()));
        assert_eq!(signed.message, transaction.message);
        if submit == "broadcast" {
            assert_eq!(network.sent, [stored]);
            assert_eq!(network.reports[0].1, json!({"txHash":hash}));
        } else {
            assert!(network.sent.is_empty());
            assert_eq!(network.reports[0].1, json!({"signed":[stored]}));
        }
    }
}

#[test]
fn tron_waits_for_its_transaction_and_reports_only_a_signature() {
    use sha2::{Digest, Sha256};
    let state = state("tron");
    let deposit = "TN3W4H6rK2ce4vX9YnFQHwKENnHjoxb3m9";
    let steps = json!([{"n":1,"kind":"tron","status":"pending","to":deposit,"data":"0x","value":"100","funding":true}]);
    let (operation, mock) = start(&state, "tron", None, 100, steps, Some(deposit));
    let hex_address = |a: &str| crate::providers::tron::tron_address_to_hex(a).unwrap();
    let (owner, to) = (hex_address(&operation.sender), hex_address(deposit));
    let url = "type.googleapis.com/protocol.TransferContract";
    // Protobuf bytes for a 100 sun transfer with fixed block and time fields.
    let body = format!("0a15{owner}1215{to}1864");
    let parameter = format!(
        "0a{:02x}{}12{:02x}{body}",
        url.len(),
        hex::encode(url),
        body.len() / 2
    );
    let contract = format!("080112{:02x}{parameter}", parameter.len() / 2);
    let raw = format!(
        "0a02a1b22208010203040506070840e807 5a{:02x}{contract}7001",
        contract.len() / 2
    )
    .replace(' ', "");
    let transaction = json!({"visible":false,"txID":hex::encode(Sha256::digest(hex::decode(&raw).unwrap())),
        "raw_data_hex":raw,"raw_data":{"contract":[{"parameter":{"value":{"amount":100,
            "owner_address":owner,"to_address":to},"type_url":url},"type":"TransferContract"}],
            "ref_block_bytes":"a1b2","ref_block_hash":"0102030405060708","expiration":1000,"timestamp":1}});
    mock.0.lock().unwrap().late_transaction = Some(transaction.clone());
    go(&state, &mock, operation, false).unwrap();
    let network = mock.0.lock().unwrap();
    assert!(network.sent.is_empty());
    let signature = network.reports[0].1["signature"].as_str().unwrap();
    assert_eq!(signature.len(), 130);
    assert_eq!(
        saved(&state).unwrap().attempts[0].tx_hash,
        transaction["txID"]
    );
}

#[test]
fn uncertain_broadcast_is_neither_reported_nor_resent() {
    let state = state("uncertain");
    let (operation, mock) = token_swap(&state);
    {
        let mut network = mock.0.lock().unwrap();
        network.broadcast_error = true;
        network.execution = None;
    }
    assert!(go(&state, &mock, operation, false).is_err());
    let pending = saved(&state).unwrap();
    assert_eq!(
        pending.attempts[0].status,
        TransactionStatus::SubmissionUnknown
    );
    assert!(go(&state, &mock, pending.clone(), true).is_err());
    {
        let mut network = mock.0.lock().unwrap();
        assert_eq!((network.sent.len(), network.reports.len()), (1, 0));
        // Once the chain shows it, the order carries on from the next step.
        network.broadcast_error = false;
        network.execution = Some(PASSED);
    }
    go(&state, &mock, pending, true).unwrap();
    assert_eq!(mock.0.lock().unwrap().sent.len(), 2);
}
