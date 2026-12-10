use std::sync::Mutex;

use tauri::State;
use zeroize::Zeroizing;

use crate::providers::uniswap::{personal_uniswap_key, uniswap_entry};
use crate::state::{AppState, validate_unlocked};

#[tauri::command]
pub(crate) async fn has_uniswap_api_key(state: State<'_, Mutex<AppState>>) -> Result<bool, String> {
    validate_unlocked(&state)?;
    Ok(personal_uniswap_key().await?.is_some())
}

#[tauri::command]
pub(crate) async fn set_uniswap_api_key(
    state: State<'_, Mutex<AppState>>,
    key: Option<String>,
) -> Result<(), String> {
    let key = key.map(Zeroizing::new);
    validate_unlocked(&state)?;
    tauri::async_runtime::spawn_blocking(move || {
        if let Some(key) = key {
            let key = key.trim();
            if key.is_empty() || key.len() > 512 || !key.bytes().all(|byte| byte.is_ascii_graphic())
            {
                return Err("Invalid Uniswap API key".into());
            }
            return uniswap_entry()?
                .set_password(key)
                .map_err(|_| "Could not save the Uniswap API key in the credential store".into());
        }
        match uniswap_entry()?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(_) => Err("Could not remove the Uniswap API key from the credential store".into()),
        }
    })
    .await
    .map_err(|_| "Uniswap credential update failed".to_string())?
}
