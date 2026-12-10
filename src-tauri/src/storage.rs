use aes_gcm::{Aes256Gcm, KeyInit, Nonce, aead::Aead};
use argon2::{Algorithm, Argon2, Params, Version};
use base64::{Engine, engine::general_purpose::STANDARD as BASE64};
use rand::RngExt;
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
};
use zeroize::Zeroize;

use crate::dto::{FiatCurrency, Wallet, WalletPayload};
use crate::state::{AppState, StoredWalletMetadata, clear_secret_string};

#[derive(Deserialize, Serialize)]
pub(crate) struct StoredWalletFile {
    pub(crate) version: u8,
    pub(crate) wallet_name: String,
    pub(crate) network: String,
    pub(crate) salt: String,
    pub(crate) nonce: String,
    pub(crate) ciphertext: String,
}

pub(crate) struct DecryptedWallet {
    wallet: Option<Wallet>,
    key: Option<[u8; 32]>,
    salt: Option<Vec<u8>>,
}

impl DecryptedWallet {
    pub(crate) fn wallet(&self) -> &Wallet {
        self.wallet.as_ref().expect("decrypted wallet is present")
    }

    pub(crate) fn wallet_mut(&mut self) -> &mut Wallet {
        self.wallet.as_mut().expect("decrypted wallet is present")
    }

    pub(crate) fn into_parts(mut self) -> (Wallet, [u8; 32], Vec<u8>) {
        (
            self.wallet.take().expect("decrypted wallet is present"),
            self.key.take().expect("decryption key is present"),
            self.salt.take().expect("storage salt is present"),
        )
    }

    fn zeroize_remaining(&mut self) {
        if let Some(wallet) = &mut self.wallet {
            clear_secret_string(&mut wallet.mnemonic);
            clear_secret_string(&mut wallet.bip39_passphrase);
        }
        if let Some(key) = &mut self.key {
            key.zeroize();
        }
        if let Some(salt) = &mut self.salt {
            salt.zeroize();
        }
    }
}

impl Drop for DecryptedWallet {
    fn drop(&mut self) {
        self.zeroize_remaining();
    }
}

pub(crate) fn read_stored_wallet(path: &PathBuf) -> Result<Option<StoredWalletFile>, String> {
    if !path.exists() {
        return Ok(None);
    }

    let contents = fs::read_to_string(path).map_err(|_| "Failed to read stored wallet")?;
    let stored = serde_json::from_str(&contents).map_err(|_| "Stored wallet file is invalid")?;
    Ok(Some(stored))
}

/// Persists an unlocked wallet; does nothing if none is loaded and updates
/// locked metadata after a successful write.
pub(crate) fn persist_state_wallet(state: &mut AppState) -> Result<(), String> {
    let Some(wallet) = state.wallet.as_ref() else {
        return Ok(());
    };
    let key = state
        .encryption_key
        .ok_or_else(|| "Wallet encryption key is not available".to_string())?;
    let salt = state
        .storage_salt
        .clone()
        .ok_or_else(|| "Wallet encryption salt is not available".to_string())?;

    let stored = encrypt_wallet(wallet, &key, &salt)?;
    if let Some(parent) = state.storage_path.parent() {
        fs::create_dir_all(parent).map_err(|_| "Failed to create wallet storage directory")?;
    }
    let contents = serde_json::to_string_pretty(&stored).map_err(|_| "Failed to encode wallet")?;
    write_wallet_atomically(&state.storage_path, contents.as_bytes())?;
    state.stored_wallet = Some(StoredWalletMetadata {
        wallet_name: stored.wallet_name,
    });
    Ok(())
}

/// A signed attempt must be durably saved before its first network submission.
fn write_wallet_atomically(path: &Path, contents: &[u8]) -> Result<(), String> {
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let temporary = parent.join(format!(
        ".vaultforge-{}.tmp",
        crate::activity::random_hex(16)
    ));
    let result = (|| {
        let mut options = fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut file = options
            .open(&temporary)
            .map_err(|_| "Failed to save wallet")?;
        file.write_all(contents)
            .map_err(|_| "Failed to save wallet")?;
        file.sync_all().map_err(|_| "Failed to save wallet")?;
        drop(file);
        fs::rename(&temporary, path).map_err(|_| "Failed to save wallet")?;
        #[cfg(unix)]
        fs::File::open(parent)
            .and_then(|directory| directory.sync_all())
            .map_err(|_| "Failed to save wallet")?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(temporary);
    }
    result
}

/// Version 18 adds hosted Uniswap operation records.
pub(crate) fn encrypt_wallet(
    wallet: &Wallet,
    key: &[u8; 32],
    salt: &[u8],
) -> Result<StoredWalletFile, String> {
    let mut nonce_bytes = [0u8; 12];
    rand::rng().fill(&mut nonce_bytes);
    let cipher = Aes256Gcm::new_from_slice(key).map_err(|_| "Failed to initialize encryption")?;
    let mut payload = WalletPayload {
        wallet_name: wallet.name.clone(),
        mnemonic: wallet.mnemonic.clone(),
        bip39_passphrase: wallet.bip39_passphrase.clone(),
        created_at: wallet.created_at.clone(),
        addresses: wallet.addresses.clone(),
        wallet_password_hash: wallet.wallet_password_hash.clone(),
        fiat_currency: wallet.fiat_currency,
        usd_exchange_rate: wallet.usd_exchange_rate,
        assets: wallet.assets.clone(),
        activity: wallet.activity.clone(),
        operations: wallet.operations.clone(),
        enabled_networks: wallet.enabled_networks.clone(),
        auto_lock_timeout_secs: wallet.auto_lock_timeout_secs,
        use_crypto_symbols: wallet.use_crypto_symbols,
        hide_below_usd: wallet.hide_below_usd,
        group_assets_by_chain: wallet.group_assets_by_chain,
        contacts: wallet.contacts.clone(),
        skip_contact_delete_confirmation: wallet.skip_contact_delete_confirmation,
    };
    let plaintext = serde_json::to_vec(&payload);
    clear_secret_string(&mut payload.mnemonic);
    clear_secret_string(&mut payload.bip39_passphrase);
    let mut plaintext = plaintext.map_err(|_| "Failed to encode wallet")?;
    let nonce = Nonce::try_from(nonce_bytes.as_slice()).map_err(|_| "Failed to create nonce")?;
    let ciphertext = cipher.encrypt(&nonce, plaintext.as_ref());
    plaintext.zeroize();
    let ciphertext = ciphertext.map_err(|_| "Failed to encrypt wallet")?;

    Ok(StoredWalletFile {
        version: if wallet.operations.iter().any(|operation| {
            operation
                .swap
                .as_ref()
                .and_then(|terms| terms.api.as_ref())
                .is_some_and(|api| api.provider == crate::swap_routes::RouteProvider::Uniswap)
        }) {
            18
        } else {
            17
        },
        wallet_name: wallet.name.clone(),
        network: "ethereum".to_string(),
        salt: BASE64.encode(salt),
        nonce: BASE64.encode(nonce_bytes),
        ciphertext: BASE64.encode(ciphertext),
    })
}

/// Decrypts stored versions 2–18, filling preferences absent from older payloads.
pub(crate) fn decrypt_wallet(
    stored: &StoredWalletFile,
    wallet_password: &str,
) -> Result<DecryptedWallet, String> {
    if !matches!(stored.version, 2..=18) {
        return Err("Unsupported wallet version".to_string());
    }
    let salt = BASE64
        .decode(&stored.salt)
        .map_err(|_| "Stored wallet salt is invalid")?;
    let nonce = BASE64
        .decode(&stored.nonce)
        .map_err(|_| "Stored wallet nonce is invalid")?;
    let ciphertext = BASE64
        .decode(&stored.ciphertext)
        .map_err(|_| "Stored wallet payload is invalid")?;
    let (mut key, salt) = derive_storage_key(wallet_password, Some(&salt))?;
    let cipher = Aes256Gcm::new_from_slice(&key).map_err(|_| {
        key.zeroize();
        "Failed to initialize encryption".to_string()
    })?;
    let nonce = Nonce::try_from(nonce.as_slice()).map_err(|_| {
        key.zeroize();
        "Stored wallet nonce is invalid".to_string()
    })?;
    let mut plaintext = cipher.decrypt(&nonce, ciphertext.as_ref()).map_err(|_| {
        key.zeroize();
        "Invalid wallet password".to_string()
    })?;
    let payload: WalletPayload = serde_json::from_slice(&plaintext).map_err(|_| {
        key.zeroize();
        plaintext.zeroize();
        "Stored wallet contents are invalid".to_string()
    })?;
    plaintext.zeroize();
    Ok(DecryptedWallet {
        wallet: Some(Wallet {
            name: payload.wallet_name,
            mnemonic: payload.mnemonic,
            bip39_passphrase: payload.bip39_passphrase,
            created_at: payload.created_at,
            addresses: payload.addresses,
            wallet_password_hash: payload.wallet_password_hash,
            fiat_currency: if stored.version >= 5 {
                payload.fiat_currency
            } else {
                FiatCurrency::Usd
            },
            usd_exchange_rate: if stored.version >= 5 {
                payload.usd_exchange_rate
            } else {
                1.0
            },
            assets: payload.assets,
            activity: payload.activity,
            operations: payload.operations,
            enabled_networks: payload.enabled_networks,
            auto_lock_timeout_secs: payload.auto_lock_timeout_secs,
            use_crypto_symbols: if stored.version >= 6 {
                payload.use_crypto_symbols
            } else {
                false
            },
            hide_below_usd: payload.hide_below_usd,
            group_assets_by_chain: payload.group_assets_by_chain,
            contacts: payload.contacts,
            skip_contact_delete_confirmation: payload.skip_contact_delete_confirmation,
        }),
        key: Some(key),
        salt: Some(salt),
    })
}

/// Derives the Argon2 storage key, generating a 16-byte salt when none is given.
pub(crate) fn derive_storage_key(
    wallet_password: &str,
    salt: Option<&[u8]>,
) -> Result<([u8; 32], Vec<u8>), String> {
    let salt = salt.map(|value| value.to_vec()).unwrap_or_else(|| {
        let mut salt = vec![0u8; 16];
        rand::rng().fill(salt.as_mut_slice());
        salt
    });
    let mut key = [0u8; 32];
    // Existing wallet files use the Argon2id v19 parameters from Argon2 0.5.
    let params =
        Params::new(19 * 1024, 2, 1, None).map_err(|_| "Invalid wallet encryption parameters")?;
    Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
        .hash_password_into(wallet_password.as_bytes(), &salt, &mut key)
        .map_err(|_| "Failed to derive wallet encryption key")?;
    Ok((key, salt))
}
#[cfg(test)]
#[path = "tests/storage.rs"]
mod tests;
