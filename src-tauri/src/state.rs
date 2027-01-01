use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use tauri::State;
use zeroize::Zeroize;

use crate::dto::{
    RefreshWarning, Wallet, WalletRefreshResult, WalletSession, default_hide_below_usd,
};
use crate::operations::operation_activity;
use crate::providers::bitcoin::{BitcoinAccountSnapshot, BitcoinPreviewCache};
use crate::storage::read_stored_wallet;
use crate::tx::evm_nonces::EvmNonceManager;

pub(crate) fn clear_secret_string(s: &mut str) {
    s.zeroize();
}

pub(crate) fn validate_unlocked(state: &State<'_, Mutex<AppState>>) -> Result<(), String> {
    let state = state.lock().map_err(|_| "State lock failed")?;
    if state.wallet.is_none() {
        return Err("No wallet exists yet".to_string());
    }
    if state.locked {
        return Err("Wallet is locked".to_string());
    }
    Ok(())
}

pub(crate) struct AppState {
    pub(crate) wallet: Option<Wallet>,
    pub(crate) locked: bool,
    pub(crate) stored_wallet: Option<StoredWalletMetadata>,
    pub(crate) encryption_key: Option<[u8; 32]>,
    pub(crate) storage_salt: Option<Vec<u8>>,
    pub(crate) wallet_generation: u64,
    pub(crate) storage_path: PathBuf,
    pub(crate) bitcoin_preview: Arc<BitcoinPreviewCache>,
    pub(crate) bitcoin_account: Option<BitcoinAccountSnapshot>,
    pub(crate) evm_nonces: EvmNonceManager,
    pub(crate) uniswap_quotes: std::collections::HashMap<String, crate::uniswap::UniswapQuote>,
    pub(crate) cctp_actions: std::collections::HashSet<(u64, String)>,
}

#[derive(Clone)]
pub(crate) struct StoredWalletMetadata {
    pub(crate) wallet_name: String,
}

impl AppState {
    pub(crate) fn from_storage(storage_path: PathBuf) -> Self {
        let stored_wallet = read_stored_wallet(&storage_path)
            .ok()
            .flatten()
            .map(|stored| StoredWalletMetadata {
                wallet_name: stored.wallet_name,
            });
        Self {
            wallet: None,
            locked: stored_wallet.is_some(),
            stored_wallet,
            encryption_key: None,
            storage_salt: None,
            wallet_generation: 0,
            storage_path,
            bitcoin_account: None,
            bitcoin_preview: Arc::default(),
            evm_nonces: EvmNonceManager::default(),
            uniswap_quotes: std::collections::HashMap::new(),
            cctp_actions: std::collections::HashSet::new(),
        }
    }

    pub(crate) fn advance_wallet_generation(&mut self) {
        self.wallet_generation = self.wallet_generation.wrapping_add(1);
        self.bitcoin_preview = Arc::default();
        self.cctp_actions.clear();
        self.uniswap_quotes.clear();
    }

    /// Cached outputs may be spent now, so previews must read them again.
    pub(crate) fn forget_bitcoin_outputs(&mut self) {
        self.bitcoin_preview = Arc::default();
        if let Some(account) = self.bitcoin_account.as_mut() {
            account.forget_outputs();
        }
    }

    pub(crate) fn can_commit_refresh(&self, wallet_generation: u64) -> bool {
        !self.locked && self.wallet.is_some() && self.wallet_generation == wallet_generation
    }
}

/// Builds a frontend session from runtime state, using Bitcoin's next receive
/// address when account discovery has completed.
pub(crate) fn session_from_state(state: &AppState) -> WalletSession {
    let Some(wallet) = state.wallet.as_ref() else {
        if let Some(stored_wallet) = state.stored_wallet.as_ref() {
            return WalletSession {
                has_wallet: true,
                locked: true,
                wallet_name: Some(stored_wallet.wallet_name.clone()),
                addresses: None,
                fiat_currency: None,
                usd_exchange_rate: None,
                assets: vec![],
                activity: vec![],
                enabled_networks: vec![],
                auto_lock_timeout_secs: None,
                use_crypto_symbols: false,
                hide_below_usd: default_hide_below_usd(),
                group_assets_by_chain: false,
                contacts: vec![],
                skip_contact_delete_confirmation: false,
            };
        }

        return WalletSession {
            has_wallet: false,
            locked: false,
            wallet_name: None,
            addresses: None,
            fiat_currency: None,
            usd_exchange_rate: None,
            assets: vec![],
            activity: vec![],
            enabled_networks: vec![],
            auto_lock_timeout_secs: None,
            use_crypto_symbols: false,
            hide_below_usd: default_hide_below_usd(),
            group_assets_by_chain: false,
            contacts: vec![],
            skip_contact_delete_confirmation: false,
        };
    };

    if state.locked {
        return WalletSession {
            has_wallet: true,
            locked: true,
            wallet_name: Some(wallet.name.clone()),
            addresses: None,
            fiat_currency: None,
            usd_exchange_rate: None,
            assets: vec![],
            activity: vec![],
            enabled_networks: vec![],
            auto_lock_timeout_secs: None,
            use_crypto_symbols: false,
            hide_below_usd: default_hide_below_usd(),
            group_assets_by_chain: false,
            contacts: vec![],
            skip_contact_delete_confirmation: false,
        };
    }

    let mut addresses = wallet.addresses.clone();
    if let Some(bitcoin_address) = state
        .bitcoin_account
        .as_ref()
        .and_then(|account| account.next_receive_address())
    {
        addresses.insert("bitcoin".to_string(), bitcoin_address.address.clone());
    }

    WalletSession {
        has_wallet: true,
        locked: false,
        wallet_name: Some(wallet.name.clone()),
        addresses: Some(addresses),
        fiat_currency: Some(wallet.fiat_currency),
        usd_exchange_rate: Some(wallet.usd_exchange_rate),
        assets: wallet.assets.clone(),
        activity: {
            let mut activity: Vec<_> = wallet
                .activity
                .iter()
                .filter(|entry| {
                    !wallet
                        .operations
                        .iter()
                        .any(|operation| operation.id == entry.id)
                })
                .cloned()
                .collect();
            activity.extend(
                wallet
                    .operations
                    .iter()
                    .filter_map(|operation| operation_activity(operation).ok()),
            );
            activity.sort_by(|left, right| right.timestamp.cmp(&left.timestamp));
            activity
        },
        enabled_networks: wallet.enabled_networks.clone(),
        auto_lock_timeout_secs: wallet.auto_lock_timeout_secs,
        use_crypto_symbols: wallet.use_crypto_symbols,
        hide_below_usd: wallet.hide_below_usd,
        group_assets_by_chain: wallet.group_assets_by_chain,
        contacts: wallet.contacts.clone(),
        skip_contact_delete_confirmation: wallet.skip_contact_delete_confirmation,
    }
}

pub(crate) fn refresh_result_from_state(
    state: &AppState,
    warnings: Vec<RefreshWarning>,
) -> WalletRefreshResult {
    WalletRefreshResult {
        session: session_from_state(state),
        warnings,
    }
}

#[cfg(test)]
#[path = "tests/state.rs"]
mod tests;
