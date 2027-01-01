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
use crate::providers::bitcoin::{BITCOIN_SCAN_MAX_INDEX, BitcoinUtxo};
use crate::utxo::covering_count;

const BITCOIN_P2WPKH_DUST_SATS: u64 = 294;
const BITCOIN_P2WPKH_INPUT_MAX_WITNESS_BYTES: u64 = 109;
/// Serialized P2TR/P2WSH output: 8-byte value, 1-byte script length, and a
/// 34-byte scriptPubKey.
const BITCOIN_MAX_ADDRESS_OUTPUT_BYTES: u64 = 43;
/// Automatic selection consolidates every spendable UTXO at or below this rate.
const BITCOIN_AUTO_UTXO_LOW_FEE_RATE: u64 = 5;
/// Automatic selection uses the minimum number of UTXOs at or above this rate.
const BITCOIN_AUTO_UTXO_HIGH_FEE_RATE: u64 = 50;
/// Extra inputs are only consolidated while their marginal fee is at most 1/50
/// (2%) of their value.
const BITCOIN_AUTO_UTXO_FEE_SHARE_DENOMINATOR: u64 = 50;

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

/// Returns UTXOs large enough to pay their own marginal input fee.
pub(crate) fn bitcoin_spendable_utxos(
    utxos: &[BitcoinUtxo],
    fee_rate_sat_vb: u64,
) -> Result<Vec<BitcoinUtxo>, String> {
    let marginal_input_fee = bitcoin_estimated_vbytes(1, 1)
        .saturating_sub(bitcoin_estimated_vbytes(0, 1))
        .checked_mul(fee_rate_sat_vb)
        .ok_or_else(|| "Bitcoin input fee overflowed".to_string())?;
    let mut spendable: Vec<BitcoinUtxo> = utxos
        .iter()
        .filter(|utxo| utxo.value > marginal_input_fee)
        .cloned()
        .collect();
    spendable.sort_by_key(|utxo| !utxo.confirmed);
    Ok(spendable)
}

/// Returns the fee and change for a prefix of `input_count` UTXOs, if the
/// prefix can cover the amount plus fee. Change below the dust limit is added
/// to the fee instead.
pub(crate) fn bitcoin_selection_terms(
    input_count: usize,
    total_sats: u64,
    amount: u64,
    fee_rate_sat_vb: u64,
) -> Option<(u64, u64)> {
    let fee_no_change = bitcoin_estimated_vbytes(input_count, 1).checked_mul(fee_rate_sat_vb)?;
    let required_no_change = amount.checked_add(fee_no_change)?;
    if total_sats < required_no_change {
        return None;
    }

    let fee_with_change = bitcoin_estimated_vbytes(input_count, 2).checked_mul(fee_rate_sat_vb)?;
    if amount
        .checked_add(fee_with_change)
        .and_then(|required| required.checked_add(BITCOIN_P2WPKH_DUST_SATS))
        .is_some_and(|required| total_sats >= required)
    {
        return Some((fee_with_change, total_sats - amount - fee_with_change));
    }

    Some((total_sats - amount, 0))
}

/// Returns the smallest prefix of spendable UTXOs that can cover the amount.
pub(crate) fn bitcoin_min_utxo_count(
    spendable: &[BitcoinUtxo],
    amount: u64,
    fee_rate_sat_vb: u64,
) -> Result<usize, String> {
    covering_count(spendable, |count, total| {
        bitcoin_selection_terms(count, total, amount, fee_rate_sat_vb).is_some()
    })?
    .ok_or_else(|| "Insufficient BTC balance for amount plus fee".to_string())
}

/// Picks an input count between the required minimum and every spendable UTXO:
/// low fee rates consolidate more inputs, high fee rates keep the minimum, and
/// extra inputs are skipped when their marginal fee exceeds 2% of their value.
pub(crate) fn bitcoin_auto_utxo_count(
    spendable: &[BitcoinUtxo],
    amount: u64,
    fee_rate_sat_vb: u64,
) -> Result<usize, String> {
    let minimum = bitcoin_min_utxo_count(spendable, amount, fee_rate_sat_vb)?;
    let total = spendable.len();
    if total <= minimum {
        return Ok(minimum);
    }

    let target = if fee_rate_sat_vb >= BITCOIN_AUTO_UTXO_HIGH_FEE_RATE {
        minimum
    } else if fee_rate_sat_vb <= BITCOIN_AUTO_UTXO_LOW_FEE_RATE {
        total
    } else {
        let span = u128::from((total - minimum) as u64);
        let weight = u128::from(BITCOIN_AUTO_UTXO_HIGH_FEE_RATE - fee_rate_sat_vb);
        let band = u128::from(BITCOIN_AUTO_UTXO_HIGH_FEE_RATE - BITCOIN_AUTO_UTXO_LOW_FEE_RATE);
        let offset = (weight * span + band / 2) / band;
        minimum + usize::try_from(offset).unwrap_or(0)
    };

    let mut count = minimum;
    while count < target {
        let marginal_fee = bitcoin_estimated_vbytes(count + 1, 2)
            .saturating_sub(bitcoin_estimated_vbytes(count, 2))
            .checked_mul(fee_rate_sat_vb)
            .ok_or_else(|| "Bitcoin input fee overflowed".to_string())?;
        if spendable[count].value
            < marginal_fee.saturating_mul(BITCOIN_AUTO_UTXO_FEE_SHARE_DENOMINATOR)
        {
            break;
        }
        count += 1;
    }
    Ok(count)
}

/// Selects confirmed UTXOs first and includes change only above the dust limit.
#[cfg(test)]
pub(crate) fn bitcoin_select_coins(
    utxos: &[BitcoinUtxo],
    amount: u64,
    fee_rate_sat_vb: u64,
) -> Result<(Vec<BitcoinUtxo>, u64, u64), String> {
    let spendable = bitcoin_spendable_utxos(utxos, fee_rate_sat_vb)?;
    let mut total = 0u64;
    for (index, utxo) in spendable.iter().enumerate() {
        total = total
            .checked_add(utxo.value)
            .ok_or_else(|| "Bitcoin selected value overflowed".to_string())?;
        if let Some((fee, change)) =
            bitcoin_selection_terms(index + 1, total, amount, fee_rate_sat_vb)
        {
            return Ok((spendable[..=index].to_vec(), fee, change));
        }
    }
    Err("Insufficient BTC balance for amount plus fee".to_string())
}

/// Selects exactly `count` spendable UTXOs in provider order.
pub(crate) fn bitcoin_select_coins_with_count(
    utxos: &[BitcoinUtxo],
    amount: u64,
    fee_rate_sat_vb: u64,
    count: usize,
) -> Result<(Vec<BitcoinUtxo>, u64, u64), String> {
    if count == 0 {
        return Err("Select at least one UTXO".to_string());
    }
    let spendable = bitcoin_spendable_utxos(utxos, fee_rate_sat_vb)?;
    if count > spendable.len() {
        return Err(format!(
            "Only {} spendable UTXOs are available",
            spendable.len()
        ));
    }
    let minimum = bitcoin_min_utxo_count(&spendable, amount, fee_rate_sat_vb)?;
    if count < minimum {
        return Err(format!(
            "At least {minimum} UTXOs are required for this amount"
        ));
    }

    let selected = spendable[..count].to_vec();
    let total = selected.iter().try_fold(0u64, |total, utxo| {
        total
            .checked_add(utxo.value)
            .ok_or_else(|| "Bitcoin selected value overflowed".to_string())
    })?;
    let (fee, change) = bitcoin_selection_terms(count, total, amount, fee_rate_sat_vb)
        .ok_or_else(|| "Insufficient BTC balance for amount plus fee".to_string())?;
    Ok((selected, fee, change))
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
    utxo_count: Option<u32>,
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

    let (selected, fee_sats, change_sats) = if let Some(count) = utxo_count {
        bitcoin_select_coins_with_count(utxos, amount_sats, fee_rate_sat_vb, count as usize)?
    } else {
        let spendable = bitcoin_spendable_utxos(utxos, fee_rate_sat_vb)?;
        let count = bitcoin_auto_utxo_count(&spendable, amount_sats, fee_rate_sat_vb)?;
        bitcoin_select_coins_with_count(utxos, amount_sats, fee_rate_sat_vb, count)?
    };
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

/// Signs every input of a checked PSBT with the key of the wallet address `from`.
/// Returns the transaction ID and the signed, unfinalized PSBT in base64.
pub(crate) fn sign_psbt(
    mnemonic: &str,
    bip39_passphrase: &str,
    from: &str,
    psbt: &bitcoin::psbt::Psbt,
) -> Result<(String, String), String> {
    let account = BitcoinAccount::from_mnemonic(mnemonic, bip39_passphrase)?;
    let owner = account.find_address(from, BITCOIN_SCAN_MAX_INDEX)?;
    let context = bitcoin_signing_context(mnemonic, bip39_passphrase, &owner)?;
    let public_key = bitcoin::PublicKey::from_slice(&context.public_key)
        .map_err(|_| "Invalid Bitcoin public key".to_string())?;
    let secp = Secp256k1::new();
    let mut signed = psbt.clone();
    let mut cache = bitcoin::sighash::SighashCache::new(&psbt.unsigned_tx);
    for (index, input) in signed.inputs.iter_mut().enumerate() {
        let utxo = input
            .witness_utxo
            .as_ref()
            .filter(|utxo| utxo.script_pubkey == context.script_pubkey)
            .ok_or_else(|| "Bitcoin input does not belong to this wallet".to_string())?;
        let hash = cache
            .p2wpkh_signature_hash(
                index,
                &utxo.script_pubkey,
                utxo.value,
                EcdsaSighashType::All,
            )
            .map_err(|_| "Bitcoin signature hash failed".to_string())?;
        let signature = secp.sign_ecdsa(
            &Message::from_digest(hash.to_byte_array()),
            &context.signing_key,
        );
        input.partial_sigs.insert(
            public_key,
            bitcoin::ecdsa::Signature {
                signature,
                sighash_type: EcdsaSighashType::All,
            },
        );
    }
    use base64::Engine;
    Ok((
        psbt.unsigned_tx.compute_txid().to_string(),
        base64::engine::general_purpose::STANDARD.encode(signed.serialize()),
    ))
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
