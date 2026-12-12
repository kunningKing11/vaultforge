use std::collections::HashMap;
use std::path::PathBuf;

use super::{
    apply_wallet_settings, delete_contact_from_state, finish_operation_recovery,
    refresh_filecoin_address, reset_wallet_settings_in_state, validate_hide_below_usd,
};
use crate::contacts::Contact;
use crate::dto::{FiatCurrency, Wallet};
use crate::state::{AppState, StoredWalletMetadata};
use crate::tests::sample_operation;

fn recovery_state(path: PathBuf) -> AppState {
    let mut state = AppState::from_storage(path);
    state.wallet = Some(Wallet {
        name: "Recovery wallet".to_string(),
        mnemonic: "test secret mnemonic".to_string(),
        bip39_passphrase: "test secret passphrase".to_string(),
        created_at: "2026-10-08T00:00:00Z".to_string(),
        addresses: HashMap::new(),
        wallet_password_hash: "test hash".to_string(),
        fiat_currency: FiatCurrency::Usd,
        usd_exchange_rate: 1.0,
        assets: vec![],
        activity: vec![],
        operations: vec![sample_operation()],
        enabled_networks: vec!["ethereum".to_string(), "base".to_string()],
        auto_lock_timeout_secs: Some(60),
        use_crypto_symbols: false,
        hide_below_usd: crate::dto::default_hide_below_usd(),
        group_assets_by_chain: false,
        contacts: Vec::new(),
        skip_contact_delete_confirmation: false,
    });
    state.stored_wallet = Some(StoredWalletMetadata {
        wallet_name: "Recovery wallet".to_string(),
    });
    state.encryption_key = Some([42; 32]);
    state.storage_salt = Some(vec![1; 16]);
    state.wallet_generation = 7;
    state.locked = false;
    state
}

#[test]
fn applies_all_wallet_settings_together() {
    let mut wallet = Wallet {
        name: "Old name".to_string(),
        mnemonic: String::new(),
        bip39_passphrase: String::new(),
        created_at: String::new(),
        addresses: HashMap::new(),
        wallet_password_hash: String::new(),
        fiat_currency: FiatCurrency::Usd,
        usd_exchange_rate: 1.0,
        assets: vec![],
        activity: vec![],
        operations: Vec::new(),
        enabled_networks: vec![],
        auto_lock_timeout_secs: None,
        use_crypto_symbols: false,
        hide_below_usd: crate::dto::default_hide_below_usd(),
        group_assets_by_chain: false,
        contacts: Vec::new(),
        skip_contact_delete_confirmation: false,
    };

    apply_wallet_settings(
        &mut wallet,
        "  Renamed wallet  ".to_string(),
        FiatCurrency::Eur,
        0.92,
        Some(300),
        true,
        2.5,
        true,
    );

    assert_eq!(wallet.name, "Renamed wallet");
    assert_eq!(wallet.fiat_currency, FiatCurrency::Eur);
    assert_eq!(wallet.usd_exchange_rate, 0.92);
    assert_eq!(wallet.auto_lock_timeout_secs, Some(300));
    assert!(wallet.use_crypto_symbols);
    assert_eq!(wallet.hide_below_usd, 2.5);
    assert!(wallet.group_assets_by_chain);
}

#[test]
fn contact_deletion_persists_the_preference_and_rolls_back_on_failure() {
    let path = std::env::temp_dir().join(format!(
        "vaultforge-contact-delete-{}",
        crate::activity::random_hex(16)
    ));
    let mut state = recovery_state(path.clone());
    let contact = |id: &str| Contact {
        id: id.into(),
        name: id.into(),
        addresses: Vec::new(),
    };
    state.wallet.as_mut().unwrap().contacts = vec![contact("first"), contact("second")];
    let password = "test contact wallet password";
    let (key, salt) = super::derive_storage_key(password, None).unwrap();

    state.encryption_key = None;
    assert!(delete_contact_from_state(&mut state, "first", true).is_err());
    let wallet = state.wallet.as_ref().unwrap();
    assert_eq!(wallet.contacts.len(), 2);
    assert!(!wallet.skip_contact_delete_confirmation);

    state.encryption_key = Some(key);
    state.storage_salt = Some(salt);
    let session = delete_contact_from_state(&mut state, "first", true).unwrap();
    assert!(session.skip_contact_delete_confirmation);
    assert_eq!(session.contacts, vec![contact("second")]);
    let session = delete_contact_from_state(&mut state, "second", false).unwrap();
    assert!(session.skip_contact_delete_confirmation);

    let stored = super::read_stored_wallet(&path).unwrap().unwrap();
    let decrypted = super::decrypt_wallet(&stored, password).unwrap();
    assert!(decrypted.wallet().contacts.is_empty());
    assert!(decrypted.wallet().skip_contact_delete_confirmation);
    std::fs::remove_file(path).unwrap();
}

#[test]
fn recovery_for_an_old_generation_does_not_lock_new_wallet() {
    let mut state = recovery_state(PathBuf::from("/nonexistent/wallet.json"));
    let original = state.wallet.as_ref().unwrap().operations.clone();
    state.advance_wallet_generation();
    assert!(finish_operation_recovery(&mut state, 7, &original, original.clone()).is_err());
    assert!(!state.locked);
    assert!(state.wallet.is_some());
    assert!(state.encryption_key.is_some());
    assert_eq!(state.wallet_generation, 8);
}

#[test]
fn recovery_persistence_failure_relocks_and_clears_secrets() {
    let path = std::env::temp_dir().join(format!(
        "vaultforge-recovery-failure-{}",
        crate::activity::random_hex(16)
    ));
    std::fs::create_dir(&path).unwrap();
    let mut state = recovery_state(path.clone());
    state.evm_nonces.reserve(1, "0xabc", 7).unwrap();
    let original = state.wallet.as_ref().unwrap().operations.clone();
    let mut recovered = original.clone();
    recovered[0].last_error = Some("provider error".to_string());
    let error = finish_operation_recovery(&mut state, 7, &original, recovered)
        .err()
        .unwrap();
    assert_eq!(error, "Failed to save wallet");
    assert!(state.locked);
    assert!(state.wallet.is_none());
    assert!(state.encryption_key.is_none());
    assert!(state.storage_salt.is_none());
    assert!(state.bitcoin_account.is_none());
    assert_eq!(state.wallet_generation, 8);
    assert!(state.evm_nonces.reserve(1, "0xabc", 7).is_ok());
    assert!(state.stored_wallet.is_some());
    std::fs::remove_dir(path).unwrap();
}

#[test]
fn recovery_snapshot_conflict_relocks_the_same_wallet() {
    let mut state = recovery_state(PathBuf::from("/nonexistent/wallet.json"));
    let original = state.wallet.as_ref().unwrap().operations.clone();
    state.wallet.as_mut().unwrap().operations[0].last_error = Some("changed".to_string());
    assert!(finish_operation_recovery(&mut state, 7, &original, original.clone()).is_err());
    assert!(state.locked);
    assert!(state.wallet.is_none());
    assert!(state.encryption_key.is_none());
}

#[test]
fn recovery_without_changes_returns_unlocked_session_without_writing() {
    let path = std::env::temp_dir().join(format!(
        "vaultforge-recovery-no-write-{}",
        crate::activity::random_hex(16)
    ));
    let mut state = recovery_state(path.clone());
    let original = state.wallet.as_ref().unwrap().operations.clone();
    let result = finish_operation_recovery(&mut state, 7, &original, original.clone()).unwrap();
    assert!(!result.session.locked);
    assert_eq!(result.session.auto_lock_timeout_secs, Some(60));
    assert!(!path.exists());
    assert!(state.wallet.is_some());
}

#[test]
fn rejects_invalid_hide_below_usd_settings() {
    assert!(validate_hide_below_usd(0.0).is_ok());
    assert!(validate_hide_below_usd(2.5).is_ok());
    for invalid in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -0.01] {
        assert!(validate_hide_below_usd(invalid).is_err());
    }
}

#[test]
fn reset_wallet_settings_restores_defaults_and_rolls_back_on_failure() {
    let path = std::env::temp_dir().join(format!(
        "vaultforge-reset-settings-{}",
        crate::activity::random_hex(16)
    ));
    let mut state = recovery_state(path.clone());
    let password = "test settings wallet password";
    let (key, salt) = super::derive_storage_key(password, None).unwrap();
    {
        let wallet = state.wallet.as_mut().unwrap();
        wallet.fiat_currency = FiatCurrency::Eur;
        wallet.usd_exchange_rate = 0.92;
        wallet.auto_lock_timeout_secs = Some(900);
        wallet.use_crypto_symbols = true;
        wallet.hide_below_usd = 10.0;
        wallet.group_assets_by_chain = false;
    }

    state.encryption_key = None;
    assert!(reset_wallet_settings_in_state(&mut state).is_err());
    let wallet = state.wallet.as_ref().unwrap();
    assert_eq!(wallet.fiat_currency, FiatCurrency::Eur);
    assert_eq!(wallet.usd_exchange_rate, 0.92);
    assert_eq!(wallet.auto_lock_timeout_secs, Some(900));
    assert!(wallet.use_crypto_symbols);
    assert_eq!(wallet.hide_below_usd, 10.0);
    assert!(!wallet.group_assets_by_chain);

    state.locked = true;
    assert!(reset_wallet_settings_in_state(&mut state).is_err());
    state.locked = false;

    state.encryption_key = Some(key);
    state.storage_salt = Some(salt);
    let session = reset_wallet_settings_in_state(&mut state).unwrap();
    assert_eq!(session.wallet_name.as_deref(), Some("Recovery wallet"));
    assert_eq!(session.fiat_currency, Some(FiatCurrency::Usd));
    assert_eq!(session.usd_exchange_rate, Some(1.0));
    assert_eq!(session.auto_lock_timeout_secs, None);
    assert!(!session.use_crypto_symbols);
    assert_eq!(session.hide_below_usd, 1.0);
    assert!(session.group_assets_by_chain);

    let stored = super::read_stored_wallet(&path).unwrap().unwrap();
    let decrypted = super::decrypt_wallet(&stored, password).unwrap();
    assert_eq!(decrypted.wallet().fiat_currency, FiatCurrency::Usd);
    assert_eq!(decrypted.wallet().auto_lock_timeout_secs, None);
    assert!(!decrypted.wallet().use_crypto_symbols);
    assert_eq!(decrypted.wallet().hide_below_usd, 1.0);
    assert!(decrypted.wallet().group_assets_by_chain);
    let _ = std::fs::remove_file(&path);
}

#[test]
fn unlock_migrates_legacy_filecoin_addresses() {
    let mnemonic = "abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon about";
    let mut wallet = Wallet {
        name: "Test Wallet".to_string(),
        mnemonic: mnemonic.to_string(),
        bip39_passphrase: String::new(),
        created_at: "2025-01-01T00:00:00Z".to_string(),
        addresses: HashMap::from([(
            "filecoin".to_string(),
            "f1fFXqnEMPFe1NoAajxRKukEBLwshG1LQQC".to_string(),
        )]),
        wallet_password_hash: "unused".to_string(),
        fiat_currency: FiatCurrency::Usd,
        usd_exchange_rate: 1.0,
        assets: vec![],
        activity: vec![],
        operations: Vec::new(),
        enabled_networks: vec!["filecoin".to_string()],
        auto_lock_timeout_secs: None,
        use_crypto_symbols: false,
        hide_below_usd: crate::dto::default_hide_below_usd(),
        group_assets_by_chain: false,
        contacts: Vec::new(),
        skip_contact_delete_confirmation: false,
    };
    refresh_filecoin_address(&mut wallet).unwrap();
    assert_eq!(
        wallet.addresses.get("filecoin").unwrap(),
        "f1qode47ievxlxzk6z2viuovedabmn3tq6t57uqhq"
    );
}
