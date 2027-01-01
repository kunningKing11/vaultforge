use futures_util::{StreamExt, future::join, stream};
use std::collections::{BTreeSet, HashMap};
use std::sync::Mutex;
use tauri::State;

use crate::assets::cached_asset;
use crate::dto::{
    Asset, AssetIdentity, FiatCurrency, RefreshWarning, RefreshWarningKind, WalletRefreshResult,
};
use crate::providers::bitcoin::BitcoinAccountSnapshot;
use crate::providers::fetch_portfolio_assets;
use crate::providers::http::ProviderClients;
use crate::providers::prices::{
    CoinGeckoPriceResponse, TokenMetadata, fetch_market_prices, fetch_token_metadata,
    fetch_usd_exchange_rate, price_id_for_asset,
};
use crate::registry::{configured_asset, network_by_id};
use crate::state::{AppState, refresh_result_from_state};
use crate::storage::persist_state_wallet;

pub(crate) struct PortfolioRefresh {
    pub(crate) assets: Vec<Asset>,
    pub(crate) warnings: Vec<RefreshWarning>,
    pub(crate) bitcoin_account: Option<BitcoinAccountSnapshot>,
    pub(crate) usd_exchange_rate: f64,
}

/// Refreshes the portfolio and discards results if the wallet changed mid-read.
#[tauri::command]
pub(crate) async fn refresh_portfolio(
    state: State<'_, Mutex<AppState>>,
    clients: State<'_, ProviderClients>,
) -> Result<WalletRefreshResult, String> {
    let (
        addresses,
        cached_assets,
        enabled_networks,
        bitcoin_account,
        fiat_currency,
        cached_usd_exchange_rate,
        wallet_generation,
        bitcoin_preview,
    ) = {
        let state = state.lock().map_err(|_| "State lock failed")?;
        if state.locked {
            return Err("Wallet is locked".to_string());
        }
        let wallet = state
            .wallet
            .as_ref()
            .ok_or_else(|| "No wallet exists yet".to_string())?;
        (
            wallet.addresses.clone(),
            wallet.assets.clone(),
            wallet.enabled_networks.clone(),
            state.bitcoin_account.clone(),
            wallet.fiat_currency,
            wallet.usd_exchange_rate,
            state.wallet_generation,
            state.bitcoin_preview.clone(),
        )
    };

    let refreshed = refresh_wallet_portfolio(
        clients.http(),
        &addresses,
        &cached_assets,
        &enabled_networks,
        bitcoin_account.as_ref(),
        fiat_currency,
        cached_usd_exchange_rate,
    )
    .await;

    let mut state = state.lock().map_err(|_| "State lock failed")?;
    if !state.can_commit_refresh(wallet_generation) {
        return Err("Wallet changed during refresh".to_string());
    }
    let wallet = state
        .wallet
        .as_mut()
        .ok_or_else(|| "No wallet exists yet".to_string())?;
    wallet.assets = refreshed.assets;
    wallet.usd_exchange_rate = refreshed.usd_exchange_rate;
    state.bitcoin_account = refreshed.bitcoin_account;
    if !std::sync::Arc::ptr_eq(&bitcoin_preview, &state.bitcoin_preview) {
        // Bitcoin was spent while the outputs were being read.
        state.forget_bitcoin_outputs();
    }
    persist_state_wallet(&mut state)?;
    Ok(refresh_result_from_state(&state, refreshed.warnings))
}

/// Refreshes wallet assets while retaining cached balances on provider failure.
pub(crate) async fn refresh_wallet_portfolio(
    client: &reqwest::Client,
    addresses: &HashMap<String, String>,
    cached_assets: &[Asset],
    enabled_networks: &[String],
    bitcoin_account: Option<&BitcoinAccountSnapshot>,
    fiat_currency: FiatCurrency,
    cached_usd_exchange_rate: f64,
) -> PortfolioRefresh {
    let balances_and_prices = async {
        let refreshed = fetch_portfolio_assets(
            client,
            addresses,
            cached_assets,
            enabled_networks,
            bitcoin_account,
        )
        .await;
        let mut assets = refreshed.assets;
        preserve_cached_market_data(&mut assets, cached_assets);
        let mut warnings: Vec<RefreshWarning> = refreshed
            .failed_networks
            .into_iter()
            .map(balance_warning)
            .collect();
        warnings.extend(refresh_asset_prices(client, &mut assets).await);
        (assets, warnings, refreshed.bitcoin_account)
    };
    let ((assets, mut warnings, bitcoin_account), exchange_rate) = join(
        balances_and_prices,
        fetch_usd_exchange_rate(client, fiat_currency),
    )
    .await;
    let usd_exchange_rate =
        exchange_rate_or_cached(exchange_rate, cached_usd_exchange_rate, &mut warnings);

    PortfolioRefresh {
        assets,
        warnings,
        bitcoin_account,
        usd_exchange_rate,
    }
}

fn exchange_rate_or_cached(
    refreshed_rate: Result<f64, String>,
    cached_rate: f64,
    warnings: &mut Vec<RefreshWarning>,
) -> f64 {
    match refreshed_rate {
        Ok(exchange_rate) => exchange_rate,
        Err(_) => {
            warnings.push(value_warning("Exchange rate"));
            cached_rate
        }
    }
}

/// Refreshes prices via CoinGecko IDs or GeckoTerminal for unlisted tokens.
pub(crate) async fn refresh_asset_prices(
    client: &reqwest::Client,
    assets: &mut [Asset],
) -> Vec<RefreshWarning> {
    let price_ids = assets.iter().filter_map(price_id_for_asset).fold(
        Vec::<&'static str>::new(),
        |mut ids, id| {
            if !ids.contains(&id) {
                ids.push(id);
            }
            ids
        },
    );
    let market = async {
        if price_ids.is_empty() {
            Ok(CoinGeckoPriceResponse::new())
        } else {
            fetch_market_prices(client, &price_ids).await
        }
    };
    let mut seen = std::collections::HashSet::new();
    let token_requests: Vec<_> = assets
        .iter()
        .filter_map(|asset| {
            if price_id_for_asset(asset).is_some() || asset.balance == "0" {
                return None;
            }
            let address = asset.token_address.as_deref()?;
            let identity = AssetIdentity::new(&asset.network, Some(address));
            seen.insert(identity.clone())
                .then_some((identity, address.to_owned()))
        })
        .collect();
    let (prices, (dynamic_tokens, failed_token_networks)) = join(
        market,
        fetch_dynamic_token_prices(
            token_requests,
            |network: String, address: String| async move {
                fetch_token_metadata(client, &network, &address).await
            },
        ),
    )
    .await;
    let mut warnings = vec![];
    let market_prices_failed = prices.is_err();
    if market_prices_failed {
        warnings.push(value_warning("Market prices"));
    }
    let prices = prices.unwrap_or_default();

    let mut missing_simple_prices = false;
    for asset in assets {
        if let Some(price_id) = price_id_for_asset(asset) {
            missing_simple_prices |= !update_simple_price(asset, &prices, price_id);
            continue;
        }
        let Some(token_address) = asset.token_address.as_deref() else {
            continue;
        };
        if let Some(metadata) =
            dynamic_tokens.get(&AssetIdentity::new(&asset.network, Some(token_address)))
        {
            update_token_metadata(asset, metadata);
        }
    }

    warnings.extend(failed_token_networks.into_iter().map(|network| {
        let name = network_by_id(&network).map_or(network.as_str(), |config| &config.name);
        value_warning(format!("{name} token prices"))
    }));
    if missing_simple_prices && !market_prices_failed {
        warnings.push(value_warning("Market prices"));
    }
    warnings
}

const TOKEN_PRICE_CONCURRENCY: usize = 2;

async fn fetch_dynamic_token_prices<Fut>(
    requests: Vec<(AssetIdentity, String)>,
    fetch: impl Fn(String, String) -> Fut,
) -> (HashMap<AssetIdentity, TokenMetadata>, BTreeSet<String>)
where
    Fut: std::future::Future<Output = Result<TokenMetadata, String>>,
{
    let mut dynamic_tokens = HashMap::new();
    let mut failed_networks = BTreeSet::new();
    let fetch = &fetch;
    let mut requests = stream::iter(requests)
        .map(|(identity, address): (AssetIdentity, String)| async move {
            let metadata = fetch(identity.network.clone(), address).await;
            (identity, metadata)
        })
        .buffer_unordered(TOKEN_PRICE_CONCURRENCY);

    while let Some((identity, result)) = requests.next().await {
        match result {
            Ok(metadata) => {
                if metadata.price_usd.is_none() {
                    failed_networks.insert(identity.network.clone());
                }
                dynamic_tokens.insert(identity, metadata);
            }
            Err(_) => {
                failed_networks.insert(identity.network);
            }
        }
    }
    (dynamic_tokens, failed_networks)
}

fn update_token_metadata(asset: &mut Asset, metadata: &TokenMetadata) {
    let configured = network_by_id(&asset.network)
        .and_then(|network| configured_asset(network, asset.token_address.as_deref()));
    if configured.is_none() {
        asset.symbol.clone_from(&metadata.symbol);
        asset.name.clone_from(&metadata.name);
    }
    if let Some(price) = metadata.price_usd {
        asset.price_usd = price;
    }
}

fn preserve_cached_market_data(assets: &mut [Asset], cached_assets: &[Asset]) {
    for asset in assets {
        let cached = cached_asset(
            cached_assets,
            &asset.network,
            asset.token_address.as_deref(),
        );
        if let Some(cached) = cached {
            asset.price_usd = cached.price_usd;
            asset.change_24h = cached.change_24h;
        }
    }
}

fn balance_warning(subject: String) -> RefreshWarning {
    RefreshWarning {
        kind: RefreshWarningKind::Balance,
        subject,
    }
}

fn value_warning(subject: impl Into<String>) -> RefreshWarning {
    RefreshWarning {
        kind: RefreshWarningKind::Value,
        subject: subject.into(),
    }
}

fn update_simple_price(
    asset: &mut crate::dto::Asset,
    prices: &CoinGeckoPriceResponse,
    price_id: &str,
) -> bool {
    let Some(price) = prices.get(price_id) else {
        return false;
    };
    let mut updated = false;
    if price.usd.is_finite() && price.usd > 0.0 {
        asset.price_usd = price.usd;
        updated = true;
    }
    if let Some(change) = price.usd_24h_change
        && change.is_finite()
    {
        asset.change_24h = change;
    }
    updated
}

#[cfg(test)]
#[path = "../tests/commands/market.rs"]
mod tests;
