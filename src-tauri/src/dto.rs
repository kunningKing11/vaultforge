use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use zeroize::Zeroize;

use crate::contacts::Contact;
use crate::operations::Operation;
use crate::tx::tx_status::TxStatus;

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "UPPERCASE")]
pub(crate) enum FiatCurrency {
    Usd,
    Eur,
    Gbp,
    Jpy,
}

impl FiatCurrency {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Usd => "USD",
            Self::Eur => "EUR",
            Self::Gbp => "GBP",
            Self::Jpy => "JPY",
        }
    }
}

pub(crate) fn default_fiat_currency() -> FiatCurrency {
    FiatCurrency::Usd
}

pub(crate) fn default_usd_exchange_rate() -> f64 {
    1.0
}

pub(crate) fn default_hide_below_usd() -> f64 {
    1.0
}

pub(crate) fn default_group_assets_by_chain() -> bool {
    true
}

#[derive(Clone, Deserialize, Serialize)]
pub(crate) struct Wallet {
    pub(crate) name: String,
    pub(crate) mnemonic: String,
    #[serde(default)]
    pub(crate) bip39_passphrase: String,
    pub(crate) created_at: String,
    pub(crate) addresses: HashMap<String, String>,
    #[serde(alias = "passphrase_hash")]
    pub(crate) wallet_password_hash: String,
    #[serde(default = "default_fiat_currency")]
    pub(crate) fiat_currency: FiatCurrency,
    #[serde(default = "default_usd_exchange_rate")]
    pub(crate) usd_exchange_rate: f64,
    pub(crate) assets: Vec<Asset>,
    pub(crate) activity: Vec<Activity>,
    #[serde(default)]
    pub(crate) operations: Vec<Operation>,
    #[serde(default = "default_enabled_networks")]
    pub(crate) enabled_networks: Vec<String>,
    #[serde(default)]
    pub(crate) auto_lock_timeout_secs: Option<u64>,
    #[serde(default)]
    pub(crate) use_crypto_symbols: bool,
    #[serde(default = "default_hide_below_usd")]
    pub(crate) hide_below_usd: f64,
    #[serde(default)]
    pub(crate) group_assets_by_chain: bool,
    #[serde(default)]
    pub(crate) contacts: Vec<Contact>,
    #[serde(default)]
    pub(crate) skip_contact_delete_confirmation: bool,
}

impl Drop for Wallet {
    fn drop(&mut self) {
        self.mnemonic.zeroize();
        self.bip39_passphrase.zeroize();
    }
}

#[derive(Clone, Deserialize, Serialize)]
pub(crate) struct WalletPayload {
    pub(crate) wallet_name: String,
    pub(crate) mnemonic: String,
    #[serde(default)]
    pub(crate) bip39_passphrase: String,
    pub(crate) created_at: String,
    pub(crate) addresses: HashMap<String, String>,
    #[serde(alias = "passphrase_hash")]
    pub(crate) wallet_password_hash: String,
    #[serde(default = "default_fiat_currency")]
    pub(crate) fiat_currency: FiatCurrency,
    #[serde(default = "default_usd_exchange_rate")]
    pub(crate) usd_exchange_rate: f64,
    pub(crate) assets: Vec<Asset>,
    pub(crate) activity: Vec<Activity>,
    #[serde(default)]
    pub(crate) operations: Vec<Operation>,
    #[serde(default = "default_enabled_networks")]
    pub(crate) enabled_networks: Vec<String>,
    #[serde(default)]
    pub(crate) auto_lock_timeout_secs: Option<u64>,
    #[serde(default)]
    pub(crate) use_crypto_symbols: bool,
    #[serde(default = "default_hide_below_usd")]
    pub(crate) hide_below_usd: f64,
    #[serde(default)]
    pub(crate) group_assets_by_chain: bool,
    #[serde(default)]
    pub(crate) contacts: Vec<Contact>,
    #[serde(default)]
    pub(crate) skip_contact_delete_confirmation: bool,
}

fn default_enabled_networks() -> Vec<String> {
    vec![
        "bitcoin".into(),
        "ethereum".into(),
        "filecoin".into(),
        "injective".into(),
        "solana".into(),
        "tron".into(),
        "xrpl".into(),
        "zcash".into(),
    ]
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub(crate) struct SolanaTokenCapabilities {
    pub(crate) program: String,
    pub(crate) extensions: Vec<u16>,
    pub(crate) send_supported: bool,
    pub(crate) swap_supported: bool,
    pub(crate) unsupported_reason: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) fee_schedule: Option<SolanaTransferFeeSchedule>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct TokenTransferTax {
    pub(crate) basis_points: u16,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) maximum_fee: Option<String>,
}

#[derive(Clone, Deserialize, Serialize)]
pub(crate) struct Asset {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) solana_token: Option<SolanaTokenCapabilities>,
    /// Display hint from chain data fetched with the asset; execution paths
    /// still revalidate taxes before signing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) transfer_tax: Option<TokenTransferTax>,
    pub(crate) symbol: String,
    #[serde(default)]
    pub(crate) unicode_symbol: Option<String>,
    pub(crate) name: String,
    pub(crate) balance: String,
    pub(crate) decimals: u32,
    pub(crate) price_usd: f64,
    pub(crate) change_24h: f64,
    pub(crate) network: String,
    #[serde(default)]
    pub(crate) token_address: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq, Hash)]
pub(crate) struct AssetIdentity {
    pub(crate) network: String,
    pub(crate) token_address: Option<String>,
}

#[derive(Clone, Deserialize, Serialize)]
pub(crate) struct ActivityEventDetail {
    pub(crate) label: String,
    pub(crate) value: String,
}

#[derive(Clone, Deserialize, Serialize)]
pub(crate) struct Activity {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) event_details: Vec<ActivityEventDetail>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) asset: Option<AssetIdentity>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) counter_asset: Option<AssetIdentity>,
    pub(crate) id: String,
    pub(crate) kind: String,
    pub(crate) title: String,
    pub(crate) subtitle: String,
    pub(crate) amount: String,
    pub(crate) status: String,
    pub(crate) timestamp: String,
    pub(crate) hash: String,
    pub(crate) from: Option<String>,
    pub(crate) to: Option<String>,
    pub(crate) network: Option<String>,
    pub(crate) payload_hash: Option<String>,
    pub(crate) signature: Option<String>,
    pub(crate) fee: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) tx_status: Option<TxStatus>,
}

#[derive(Serialize)]
pub(crate) struct WalletSession {
    pub(crate) has_wallet: bool,
    pub(crate) locked: bool,
    pub(crate) wallet_name: Option<String>,
    pub(crate) addresses: Option<HashMap<String, String>>,
    pub(crate) fiat_currency: Option<FiatCurrency>,
    pub(crate) usd_exchange_rate: Option<f64>,
    pub(crate) assets: Vec<Asset>,
    pub(crate) activity: Vec<Activity>,
    #[serde(default)]
    pub(crate) enabled_networks: Vec<String>,
    #[serde(default)]
    pub(crate) auto_lock_timeout_secs: Option<u64>,
    #[serde(default)]
    pub(crate) use_crypto_symbols: bool,
    pub(crate) hide_below_usd: f64,
    pub(crate) group_assets_by_chain: bool,
    #[serde(default)]
    pub(crate) contacts: Vec<Contact>,
    #[serde(default)]
    pub(crate) skip_contact_delete_confirmation: bool,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum RefreshWarningKind {
    Balance,
    Value,
}

#[derive(Clone, Serialize)]
pub(crate) struct RefreshWarning {
    pub(crate) kind: RefreshWarningKind,
    pub(crate) subject: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct WalletRefreshResult {
    pub(crate) session: WalletSession,
    pub(crate) warnings: Vec<RefreshWarning>,
}

/// Reviewed Solana token terms; all amounts and epochs cross the UI as strings.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SolanaTransferFeeSchedule {
    pub(crate) epoch: String,
    pub(crate) basis_points: u16,
    pub(crate) maximum_fee: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SolanaTokenSendSource {
    pub(crate) address: String,
    pub(crate) amount: String,
    pub(crate) fee: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SolanaTokenSendReview {
    pub(crate) token_program: String,
    pub(crate) mint_extensions: Vec<u16>,
    pub(crate) fee_schedule: Option<SolanaTransferFeeSchedule>,
    pub(crate) sources: Vec<SolanaTokenSendSource>,
    pub(crate) transfer_fee: String,
    pub(crate) recipient_amount: String,
    pub(crate) account_rent_lamports: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct BitcoinUtxoOption {
    pub(crate) count: u32,
    pub(crate) fee_sats: String,
    pub(crate) change_sats: String,
    pub(crate) total_sats: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct BitcoinSendPreview {
    pub(crate) fee_rate_sat_vb: u64,
    pub(crate) total_utxos: u32,
    pub(crate) minimum_utxos: u32,
    pub(crate) auto_utxos: u32,
    pub(crate) balance_sats: String,
    pub(crate) max_send_sats: String,
    pub(crate) options: Vec<BitcoinUtxoOption>,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct TransferFeePreview {
    pub(crate) fee_amount: String,
    pub(crate) fee_symbol: String,
    pub(crate) decimals: u32,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SignedTransaction {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) solana_token_send: Option<SolanaTokenSendReview>,
    pub(crate) token_address: Option<String>,
    pub(crate) from: String,
    pub(crate) to: String,
    pub(crate) symbol: String,
    pub(crate) amount: String,
    pub(crate) note: String,
    #[serde(default)]
    pub(crate) destination_tag: Option<u32>,
    pub(crate) network: String,
    pub(crate) nonce: String,
    pub(crate) signed_at: String,
    pub(crate) payload_hash: String,
    pub(crate) signature: String,
    pub(crate) fee_amount: String,
    pub(crate) fee_symbol: String,
    pub(crate) total_debit: String,
    pub(crate) post_balance: String,
    pub(crate) decimals: u32,
    pub(crate) fiat_value: f64,
    pub(crate) raw_tx: Option<String>,
    pub(crate) tx_hash: Option<String>,
}

#[cfg(test)]
#[path = "tests/dto.rs"]
mod tests;
