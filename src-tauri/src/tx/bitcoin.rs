use bitcoin::{
    Address, Amount, CompressedPublicKey, EcdsaSighashType, Network, OutPoint, ScriptBuf, Sequence,
    Transaction, TxIn, TxOut, Txid, Witness, absolute::LockTime, consensus, hashes::Hash,
    secp256k1::Message, secp256k1::Secp256k1, secp256k1::SecretKey, transaction::Version,
};
use std::collections::BTreeMap;
use std::str::FromStr;
use zeroize::Zeroize;

use crate::address::bitcoin::parse_address;
use crate::derivation::{
    BitcoinAccount, BitcoinDerivedAddress, BitcoinKeyOrigin, secp256k1_private_key_from_mnemonic,
};
use crate::providers::bitcoin::BitcoinUtxo;

const BITCOIN_P2WPKH_DUST_SATS: u64 = 294;
const BITCOIN_P2WPKH_INPUT_MAX_WITNESS_BYTES: u64 = 109;
/// Serialized P2TR/P2WSH output: 8-byte value, 1-byte script length, and a
/// 34-byte scriptPubKey.
const BITCOIN_MAX_ADDRESS_OUTPUT_BYTES: u64 = 43;

#[derive(Clone)]
pub(crate) struct BitcoinTxInput {
    pub(crate) utxo: BitcoinUtxo,
    pub(crate) signing_context_index: usize,
}

pub(crate) struct BitcoinSignedTransfer {
    pub(crate) txid: String,
    pub(crate) raw_tx_hex: String,
    pub(crate) first_signature_hex: String,
    pub(crate) fee_sats: u64,
    pub(crate) post_balance: u64,
}

struct BitcoinSigningContext {
    origin: BitcoinKeyOrigin,
    address: String,
    signing_key: SecretKey,
    public_key: Vec<u8>,
    script_pubkey: ScriptBuf,
}

fn bitcoin_script_pubkey_from_address(address: &str) -> Result<ScriptBuf, String> {
    Ok(parse_address(address)?.script_pubkey())
}

/// Coin selection sizes every output as the largest supported address output
/// so Taproot or P2WSH recipients cannot cause fee underpayment. P2WPKH change
/// is therefore overestimated by 12 bytes, never underestimated.
pub(crate) fn bitcoin_estimated_vbytes(input_count: usize, output_count: usize) -> u64 {
    let input_count = input_count as u64;
    let output_count = output_count as u64;
    let stripped_bytes = 4u64
        .saturating_add(bitcoin_varint_len(input_count as usize))
        .saturating_add(input_count.saturating_mul(41))
        .saturating_add(bitcoin_varint_len(output_count as usize))
        .saturating_add(output_count.saturating_mul(BITCOIN_MAX_ADDRESS_OUTPUT_BYTES))
        .saturating_add(4);
    let weight = stripped_bytes
        .saturating_mul(4)
        .saturating_add(2)
        .saturating_add(input_count.saturating_mul(BITCOIN_P2WPKH_INPUT_MAX_WITNESS_BYTES));
    weight.saturating_add(3) / 4
}

fn bitcoin_varint_len(value: usize) -> u64 {
    match value {
        0..=0xfc => 1,
        0xfd..=0xffff => 3,
        0x1_0000..=0xffff_ffff => 5,
        _ => 9,
    }
}

/// Selects confirmed UTXOs first and includes change only above the dust limit.
pub(crate) fn bitcoin_select_coins(
    utxos: &[BitcoinUtxo],
    amount: u64,
    fee_rate_sat_vb: u64,
) -> Result<(Vec<BitcoinUtxo>, u64, u64), String> {
    let mut selected = vec![];
    let mut total = 0u64;
    let marginal_input_fee = bitcoin_estimated_vbytes(1, 1)
        .saturating_sub(bitcoin_estimated_vbytes(0, 1))
        .checked_mul(fee_rate_sat_vb)
        .ok_or_else(|| "Bitcoin input fee overflowed".to_string())?;
    for utxo in utxos
        .iter()
        .filter(|utxo| utxo.value > marginal_input_fee)
        .filter(|u| u.confirmed)
        .chain(
            utxos
                .iter()
                .filter(|utxo| utxo.value > marginal_input_fee)
                .filter(|u| !u.confirmed),
        )
    {
        selected.push(utxo.clone());
        total = total
            .checked_add(utxo.value)
            .ok_or_else(|| "Bitcoin selected value overflowed".to_string())?;

        let fee_no_change = bitcoin_estimated_vbytes(selected.len(), 1)
            .checked_mul(fee_rate_sat_vb)
            .ok_or_else(|| "Bitcoin transaction fee overflowed".to_string())?;
        let required_no_change = amount
            .checked_add(fee_no_change)
            .ok_or_else(|| "Bitcoin amount plus fee overflowed".to_string())?;
        if total < required_no_change {
            continue;
        }

        let fee_with_change = bitcoin_estimated_vbytes(selected.len(), 2)
            .checked_mul(fee_rate_sat_vb)
            .ok_or_else(|| "Bitcoin transaction fee overflowed".to_string())?;
        let required_with_change = amount
            .checked_add(fee_with_change)
            .and_then(|required| required.checked_add(BITCOIN_P2WPKH_DUST_SATS));
        if required_with_change.is_some_and(|required| total >= required) {
            return Ok((selected, fee_with_change, total - amount - fee_with_change));
        }

        return Ok((selected, total - amount, 0));
    }
    Err("Insufficient BTC balance for amount plus fee".to_string())
}

pub(crate) fn bitcoin_signed_transfer(
    mnemonic: &str,
    bip39_passphrase: &str,
    from_address: &str,
    to_address: &str,
    amount_sats: u64,
    utxos: &[BitcoinUtxo],
    fee_rate_sat_vb: u64,
    change_address: &BitcoinDerivedAddress,
) -> Result<BitcoinSignedTransfer, String> {
    if amount_sats == 0 {
        return Err("Amount must be greater than zero".to_string());
    }

    let account = BitcoinAccount::from_mnemonic(mnemonic, bip39_passphrase)?;
    if account.primary_address()?.address != from_address {
        return Err("Derived BTC key does not match wallet BTC address".to_string());
    }
    if account.derive_address(change_address.origin)? != *change_address {
        return Err("Bitcoin change address does not belong to this wallet".to_string());
    }
    for utxo in utxos {
        if account.derive_address(utxo.owner.origin)? != utxo.owner {
            return Err("Bitcoin UTXO address does not belong to this wallet".to_string());
        }
    }

    let (selected, fee_sats, change_sats) =
        bitcoin_select_coins(utxos, amount_sats, fee_rate_sat_vb)?;
    let wallet_total = utxos.iter().try_fold(0u64, |total, utxo| {
        total
            .checked_add(utxo.value)
            .ok_or_else(|| "Bitcoin wallet balance overflowed".to_string())
    })?;

    let mut contexts = Vec::<BitcoinSigningContext>::new();
    let mut context_by_origin = BTreeMap::<BitcoinKeyOrigin, usize>::new();
    let mut inputs = Vec::with_capacity(selected.len());
    for utxo in selected {
        let origin = utxo.owner.origin;
        let context_index = if let Some(index) = context_by_origin.get(&origin).copied() {
            let context = contexts
                .get(index)
                .ok_or_else(|| "Bitcoin signing context is missing".to_string())?;
            if context.address != utxo.owner.address {
                return Err("Bitcoin UTXO address does not match its key origin".to_string());
            }
            index
        } else {
            let context = bitcoin_signing_context(mnemonic, bip39_passphrase, &utxo.owner)?;
            let index = contexts.len();
            contexts.push(context);
            context_by_origin.insert(origin, index);
            index
        };
        inputs.push(BitcoinTxInput {
            signing_context_index: context_index,
            utxo,
        });
    }

    let mut tx = Transaction {
        version: Version::TWO,
        lock_time: LockTime::ZERO,
        input: Vec::with_capacity(inputs.len()),
        output: Vec::with_capacity(if change_sats > 0 { 2 } else { 1 }),
    };
    for input in &inputs {
        let txid = Txid::from_str(&input.utxo.txid)
            .map_err(|_| "Invalid Bitcoin UTXO transaction id".to_string())?;
        tx.input.push(TxIn {
            previous_output: OutPoint {
                txid,
                vout: input.utxo.vout,
            },
            script_sig: ScriptBuf::new(),
            sequence: Sequence::MAX,
            witness: Witness::new(),
        });
    }
    tx.output.push(TxOut {
        value: Amount::from_sat(amount_sats),
        script_pubkey: bitcoin_script_pubkey_from_address(to_address)?,
    });
    if change_sats > 0 {
        tx.output.push(TxOut {
            value: Amount::from_sat(change_sats),
            script_pubkey: bitcoin_script_pubkey_from_address(&change_address.address)?,
        });
    }

    let secp = Secp256k1::new();
    let mut signatures = Vec::with_capacity(inputs.len());
    for (index, input) in inputs.iter().enumerate() {
        let context = contexts
            .get(input.signing_context_index)
            .ok_or_else(|| "Bitcoin signing context is missing".to_string())?;
        if context.origin != input.utxo.owner.origin || context.address != input.utxo.owner.address
        {
            return Err("Bitcoin input does not match its signing context".to_string());
        }
        let sighash = bitcoin::sighash::SighashCache::new(&tx)
            .p2wpkh_signature_hash(
                index,
                &context.script_pubkey,
                Amount::from_sat(input.utxo.value),
                EcdsaSighashType::All,
            )
            .map_err(|_| "Bitcoin signature hash failed".to_string())?;
        let signature = bitcoin::ecdsa::Signature::sighash_all(secp.sign_ecdsa(
            &Message::from_digest(sighash.to_byte_array()),
            &context.signing_key,
        ));
        signatures.push(signature.to_vec());
    }

    for (index, (input, signature)) in inputs.iter().zip(&signatures).enumerate() {
        let context = contexts
            .get(input.signing_context_index)
            .ok_or_else(|| "Bitcoin signing context is missing".to_string())?;
        tx.input[index].witness = Witness::from_slice(&[signature, &context.public_key]);
    }

    Ok(BitcoinSignedTransfer {
        txid: tx.compute_txid().to_string(),
        raw_tx_hex: hex::encode(consensus::serialize(&tx)),
        first_signature_hex: signatures.first().map(hex::encode).unwrap_or_default(),
        fee_sats,
        post_balance: wallet_total
            .checked_sub(amount_sats)
            .and_then(|balance| balance.checked_sub(fee_sats))
            .ok_or_else(|| "Bitcoin post-transaction balance underflowed".to_string())?,
    })
}

fn bitcoin_signing_context(
    mnemonic: &str,
    bip39_passphrase: &str,
    derived: &BitcoinDerivedAddress,
) -> Result<BitcoinSigningContext, String> {
    let path = derived.origin.derivation_path();
    let mut private_key = secp256k1_private_key_from_mnemonic(mnemonic, bip39_passphrase, &path)?;
    let result = (|| {
        let signing_key = SecretKey::from_slice(&private_key)
            .map_err(|_| "Invalid Bitcoin private key".to_string())?;
        let secp = Secp256k1::new();
        let public_key = CompressedPublicKey(bitcoin::secp256k1::PublicKey::from_secret_key(
            &secp,
            &signing_key,
        ));
        let address = Address::p2wpkh(&public_key, Network::Bitcoin);
        if address.to_string() != derived.address {
            return Err("Bitcoin key origin does not match its address".to_string());
        }
        Ok(BitcoinSigningContext {
            origin: derived.origin,
            address: derived.address.clone(),
            signing_key,
            public_key: public_key.to_bytes().to_vec(),
            script_pubkey: address.script_pubkey(),
        })
    })();
    private_key.zeroize();
    result
}

#[cfg(test)]
#[path = "../tests/tx/bitcoin.rs"]
mod tests;
