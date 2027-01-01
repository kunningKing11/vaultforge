//! Turns the steps of a GUM order into checked, typed signing instructions.
//! Nothing here depends on the router behind the order.
use crate::tx::evm::{EvmCall, build_erc20_transfer_call, evm_address_word, evm_uint_word};
use base64::{Engine, engine::general_purpose::STANDARD};
use bitcoin::psbt::Psbt;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use solana_instruction::{AccountMeta, Instruction};
use solana_message::VersionedMessage;
use solana_pubkey::Pubkey;
use solana_transaction::versioned::VersionedTransaction;

const MAX_STEPS: usize = 12;
const MAX_CALL_BYTES: usize = 100_000;
const MAX_BITCOIN_FEE: u64 = 500_000;
const MAX_BITCOIN_FEE_RATE: u64 = 500;
const MAX_TRON_LIFETIME_MS: u64 = 11 * 60_000;
const TRON_FEE_LIMITS: std::ops::RangeInclusive<u64> = 5_000_000..=200_000_000;
pub(super) const MAX_TRON_FEE: u64 = *TRON_FEE_LIMITS.end();
const SYSTEM: &str = "11111111111111111111111111111111";
const ATA: &str = "ATokenGPvbdGVxr1b2hvZbsiqW5xWH25efTNsLJA8knL";
pub(super) const TOKEN_PROGRAMS: [&str; 2] = [
    crate::solana_tokens::CLASSIC,
    crate::solana_tokens::TOKEN_2022,
];
/// Token permissions and transfers that a router call may never make directly.
const TOKEN_CALLS: [&str; 13] = [
    "095ea7b3", // approve(address,uint256)
    "39509351", // increaseAllowance(address,uint256)
    "d73dd623", // increaseApproval(address,uint256)
    "a9059cbb", // transfer(address,uint256)
    "23b872dd", // transferFrom(address,address,uint256)
    "d505accf", // ERC-2612 permit
    "8fcbaf0c", // DAI permit
    "87517c45", // Permit2 approve
    "a22cb465", // setApprovalForAll(address,bool)
    "42842e0e", // safeTransferFrom(address,address,uint256)
    "b88d4fde", // safeTransferFrom(address,address,uint256,bytes)
    "f242432a", // ERC-1155 safeTransferFrom
    "2eb2c2d6", // ERC-1155 safeBatchTransferFrom
];

/// The reviewed movement every step is held to.
#[derive(Clone, Debug)]
pub(super) struct Transfer {
    pub(super) network: String,
    pub(super) sender: String,
    pub(super) token: Option<String>,
    pub(super) decimals: u8,
    pub(super) amount: u128,
    /// Router fee in the source chain's coin, as quoted.
    pub(super) native_fee: u128,
    /// Same-chain output: token (or native) and the reviewed minimum.
    pub(super) output: Option<(Option<String>, u128)>,
    /// Other tokens the wallet holds on the source network.
    pub(super) held: Vec<String>,
}

impl Transfer {
    pub(super) fn native_cap(&self) -> u128 {
        if self.token.is_none() {
            self.amount
        } else {
            self.native_fee
        }
    }
}

#[derive(Clone, Debug)]
pub(super) enum Action {
    Evm {
        call: EvmCall,
        spender: Option<String>,
        gas: u64,
    },
    Solana {
        transaction: Box<VersionedTransaction>,
        raw: String,
        broadcast: bool,
    },
    Tron {
        call: EvmCall,
        spender: Option<String>,
        /// Absent while the API waits for the step before it.
        transaction: Option<Value>,
        fee: u64,
    },
    Bitcoin {
        psbt: Box<Psbt>,
        fee: u64,
    },
    Manual,
}

#[derive(Clone, Debug)]
pub(super) struct Step {
    pub(super) n: u64,
    pub(super) done: bool,
    pub(super) funding: bool,
    /// A single plain transfer to the order's deposit address.
    pub(super) exact: bool,
    pub(super) action: Action,
}

fn text<'a>(value: &'a Value, field: &str) -> Result<&'a str, String> {
    value[field]
        .as_str()
        .ok_or_else(|| format!("GUM step is missing {field}"))
}

fn units(value: &Value, field: &str) -> Result<u128, String> {
    let number = text(value, field)?;
    match number.strip_prefix("0x") {
        Some(hex) => u128::from_str_radix(hex, 16).ok(),
        None => number
            .bytes()
            .all(|b| b.is_ascii_digit())
            .then(|| number.parse().ok())
            .flatten(),
    }
    .ok_or_else(|| format!("GUM step has an invalid {field}"))
}

fn calldata(value: &Value) -> Result<Vec<u8>, String> {
    let bytes = hex::decode(
        text(value, "data")?
            .strip_prefix("0x")
            .ok_or("GUM step has invalid call data")?,
    )
    .map_err(|_| "GUM step has invalid call data")?;
    if bytes.len() > MAX_CALL_BYTES {
        return Err("GUM step has oversized call data".into());
    }
    Ok(bytes)
}

/// Shared 20-byte account form for EVM and TRON comparisons.
pub(super) fn account(network: &str, address: &str) -> Result<String, String> {
    if network == "tron" {
        Ok(crate::providers::tron::tron_address_to_hex(address)?[2..].to_owned())
    } else {
        Ok(hex::encode(&evm_address_word(address)?[12..]))
    }
}

fn check_approval(
    transfer: &Transfer,
    step: &Value,
    data: &[u8],
) -> Result<(String, String, u128), String> {
    let token = text(step, "token")?;
    let spender = text(step, "spender")?;
    let amount = units(step, "amount")?;
    let reviewed = transfer
        .token
        .as_deref()
        .ok_or("GUM asked to approve a token for a native coin swap")?;
    let network = &transfer.network;
    let spender_id = account(network, spender)?;
    let mut expected = vec![0x09, 0x5e, 0xa7, 0xb3];
    expected.extend_from_slice(&evm_address_word(&format!("0x{spender_id}"))?);
    expected.extend_from_slice(&evm_uint_word(amount));
    if account(network, token)? != account(network, reviewed)?
        || spender_id == account(network, &transfer.sender)?
        || spender_id == "0".repeat(40)
        || amount > transfer.amount
        || data != expected
    {
        return Err("GUM approval does not match the reviewed token and amount".into());
    }
    Ok((token.to_owned(), spender.to_owned(), amount))
}

/// Exactly `transfer(recipient, amount)` on the reviewed token, or the native coin.
fn plain_transfer(transfer: &Transfer, recipient: &str) -> Result<EvmCall, String> {
    match &transfer.token {
        None => Ok(EvmCall {
            to: recipient.to_owned(),
            value: transfer.amount,
            data: vec![],
        }),
        Some(token) => {
            let id = format!("0x{}", account(&transfer.network, recipient)?);
            let mut call = build_erc20_transfer_call(&id, &id, transfer.amount)?;
            call.to = token.clone();
            Ok(call)
        }
    }
}

fn same_call(network: &str, left: &EvmCall, right: &EvmCall) -> Result<bool, String> {
    Ok(account(network, &left.to)? == account(network, &right.to)?
        && left.value == right.value
        && left.data == right.data)
}

fn check_router_call(transfer: &Transfer, call: &EvmCall) -> Result<(), String> {
    let network = &transfer.network;
    let to = account(network, &call.to)?;
    let mut forbidden = vec![account(network, &transfer.sender)?];
    for token in transfer.token.iter().chain(&transfer.held) {
        forbidden.push(account(network, token)?);
    }
    let selector = hex::encode(call.data.get(..4).unwrap_or_default());
    if forbidden.contains(&to) || TOKEN_CALLS.contains(&selector.as_str()) {
        return Err("GUM asked to call a token or your wallet directly".into());
    }
    Ok(())
}

fn varint(mut value: u64, out: &mut Vec<u8>) {
    while value > 0x7f {
        out.push((value as u8 & 0x7f) | 0x80);
        value >>= 7;
    }
    out.push(value as u8);
}

fn int_field(field: u64, value: u64, out: &mut Vec<u8>) {
    if value != 0 {
        varint(field << 3, out);
        varint(value, out);
    }
}

fn bytes_field(field: u64, value: &[u8], out: &mut Vec<u8>) {
    if !value.is_empty() {
        varint((field << 3) | 2, out);
        varint(value.len() as u64, out);
        out.extend_from_slice(value);
    }
}

/// Re-encodes the TRON transaction from the checked call, so neither its JSON
/// nor its signed bytes can carry anything else. Returns its fee limit.
fn check_tron_transaction(
    sender: &str,
    call: &EvmCall,
    memo: Option<&str>,
    transaction: &Value,
) -> Result<u64, String> {
    let mismatch = || "GUM's TRON transaction does not match its step".to_string();
    let raw = &transaction["raw_data"];
    let short_hex = |field: &str, length: usize| {
        raw[field]
            .as_str()
            .filter(|s| s.len() == length)
            .and_then(|s| hex::decode(s).ok())
            .ok_or_else(mismatch)
    };
    let number = |field: &str| raw[field].as_u64().ok_or_else(mismatch);
    let block_bytes = short_hex("ref_block_bytes", 4)?;
    let block_hash = short_hex("ref_block_hash", 16)?;
    let (timestamp, expiration) = (number("timestamp")?, number("expiration")?);
    let fee = raw
        .get("fee_limit")
        .map_or(Ok(0), |_| number("fee_limit"))?;
    let value = u64::try_from(call.value).map_err(|_| mismatch())?;
    let native = call.data.is_empty();
    if timestamp == 0
        || expiration <= timestamp
        || expiration - timestamp > MAX_TRON_LIFETIME_MS
        || (native && fee != 0)
        || (!native && !TRON_FEE_LIMITS.contains(&fee))
    {
        return Err(mismatch());
    }
    let owner = crate::providers::tron::tron_address_to_hex(sender)?;
    let to = crate::providers::tron::tron_address_to_hex(&call.to)?;
    let decode = |s: &str| hex::decode(s).map_err(|_| mismatch());
    let mut body = vec![];
    bytes_field(1, &decode(&owner)?, &mut body);
    bytes_field(2, &decode(&to)?, &mut body);
    int_field(3, value, &mut body);
    bytes_field(4, &call.data, &mut body);
    let (kind, name) = if native {
        (1, "TransferContract")
    } else {
        (31, "TriggerSmartContract")
    };
    let url = format!("type.googleapis.com/protocol.{name}");
    let mut parameter = vec![];
    bytes_field(1, url.as_bytes(), &mut parameter);
    bytes_field(2, &body, &mut parameter);
    let mut contract = vec![];
    int_field(1, kind, &mut contract);
    bytes_field(2, &parameter, &mut contract);
    let mut bytes = vec![];
    bytes_field(1, &block_bytes, &mut bytes);
    bytes_field(4, &block_hash, &mut bytes);
    int_field(8, expiration, &mut bytes);
    bytes_field(10, &decode(memo.unwrap_or_default())?, &mut bytes);
    bytes_field(11, &contract, &mut bytes);
    int_field(14, timestamp, &mut bytes);
    int_field(18, fee, &mut bytes);

    let mut fields = json!({"owner_address": owner});
    if native {
        fields["amount"] = json!(value);
        fields["to_address"] = json!(to);
    } else {
        fields["contract_address"] = json!(to);
        fields["data"] = json!(hex::encode(&call.data));
        if value > 0 {
            fields["call_value"] = json!(value);
        }
    }
    let mut expected = json!({
        "contract": [{"parameter": {"value": fields, "type_url": url}, "type": name}],
        "ref_block_bytes": hex::encode(&block_bytes),
        "ref_block_hash": hex::encode(&block_hash),
        "expiration": expiration,
        "timestamp": timestamp,
    });
    if fee > 0 {
        expected["fee_limit"] = json!(fee);
    }
    if let Some(memo) = memo {
        expected["data"] = json!(memo);
    }
    if *raw != expected
        || transaction["visible"] != false
        || transaction["raw_data_hex"] != hex::encode(&bytes)
        || transaction["txID"] != hex::encode(Sha256::digest(&bytes))
        || transaction.as_object().is_none_or(|o| o.len() != 4)
    {
        return Err(mismatch());
    }
    Ok(if native {
        crate::providers::tron::TRON_NATIVE_FEE_SUN
    } else {
        fee
    })
}

fn solana_key(value: &str) -> Result<Pubkey, String> {
    crate::tx::swap_solana::key(value)
}

fn token_account(owner: &Pubkey, mint: &Pubkey, program: &Pubkey) -> Pubkey {
    spl_associated_token_account_interface::address::get_associated_token_address_with_program_id(
        owner, mint, program,
    )
}

/// The only instructions a plain Solana deposit may contain.
fn deposit_instructions(
    transfer: &Transfer,
    deposit: &str,
    program: &str,
) -> Result<Vec<Instruction>, String> {
    let amount = u64::try_from(transfer.amount).map_err(|_| "Solana amount is too large")?;
    let Some(token) = &transfer.token else {
        return crate::tx::solana::native_transfer_instructions(&transfer.sender, deposit, amount);
    };
    let (sender, to) = (solana_key(&transfer.sender)?, solana_key(deposit)?);
    let (mint, program) = (solana_key(token)?, solana_key(program)?);
    let destination = token_account(&to, &mint, &program);
    let mut data = vec![12];
    data.extend_from_slice(&amount.to_le_bytes());
    data.push(transfer.decimals);
    Ok(vec![
        Instruction {
            program_id: solana_key(ATA)?,
            accounts: vec![
                AccountMeta::new(sender, true),
                AccountMeta::new(destination, false),
                AccountMeta::new_readonly(to, false),
                AccountMeta::new_readonly(mint, false),
                AccountMeta::new_readonly(solana_key(SYSTEM)?, false),
                AccountMeta::new_readonly(program, false),
            ],
            data: vec![1],
        },
        Instruction {
            program_id: program,
            accounts: vec![
                AccountMeta::new(token_account(&sender, &mint, &program), false),
                AccountMeta::new_readonly(mint, false),
                AccountMeta::new(destination, false),
                AccountMeta::new_readonly(sender, true),
            ],
            data,
        },
    ])
}

fn is_solana_deposit(
    transfer: &Transfer,
    deposit: &str,
    transaction: &VersionedTransaction,
) -> Result<bool, String> {
    let sender = solana_key(&transfer.sender)?;
    let hash = transaction.message.recent_blockhash();
    for program in TOKEN_PROGRAMS {
        let instructions = deposit_instructions(transfer, deposit, program)?;
        let v0 =
            solana_message::v0::Message::try_compile(&sender, &instructions, &[], hash.clone())
                .map_err(|_| "Solana deposit could not be rebuilt")?;
        let legacy =
            solana_message::Message::new_with_blockhash(&instructions, Some(&sender), hash);
        if transaction.message == VersionedMessage::V0(v0)
            || transaction.message == VersionedMessage::Legacy(legacy)
        {
            return Ok(true);
        }
    }
    Ok(false)
}

fn check_solana(
    transfer: &Transfer,
    step: &Value,
) -> Result<(Box<VersionedTransaction>, bool), String> {
    let broadcast = match text(step, "submit")? {
        "broadcast" => true,
        "return" => false,
        _ => return Err("GUM asked for an unknown Solana submission".into()),
    };
    let raw = text(step, "transaction")?;
    let transaction = crate::tx::swap_solana::decode(raw)?;
    let sender = solana_key(&transfer.sender)?;
    let keys = transaction.message.static_account_keys();
    let signers = usize::from(transaction.message.header().num_required_signatures);
    let canonical = wincode::serialize(&transaction).map_err(|_| "Invalid Solana transaction")?;
    if keys.first() != Some(&sender)
        || transaction.signatures.len() != signers
        || transaction.signatures.first() != Some(&Default::default())
        || STANDARD.encode(canonical) != raw
        || (broadcast && transaction.signatures[1..].contains(&Default::default()))
    {
        return Err("GUM's Solana transaction is not paid by this wallet".into());
    }
    if let Some(blockhash) = step["lifetime"]["blockhash"].as_str()
        && blockhash != transaction.message.recent_blockhash().to_string()
    {
        return Err("GUM's Solana deadline does not match its transaction".into());
    }
    for instruction in transaction.message.instructions() {
        let program = keys
            .get(usize::from(instruction.program_id_index))
            .ok_or("Invalid Solana program")?
            .to_string();
        let data = &instruction.data;
        let allowed = if program == SYSTEM {
            // Create account, transfer, and their seeded forms. Never assign,
            // allocate, or a durable nonce, which would not expire.
            data.get(..4)
                .and_then(|tag| tag.try_into().ok())
                .is_some_and(|tag| matches!(u32::from_le_bytes(tag), 0 | 2 | 3 | 11))
        } else if TOKEN_PROGRAMS.contains(&program.as_str()) {
            match data.first() {
                // Set authority and burns.
                Some(6 | 8 | 15) => false,
                Some(4 | 13) => data
                    .get(1..9)
                    .and_then(|n| n.try_into().ok())
                    .is_some_and(|n| u128::from(u64::from_le_bytes(n)) <= transfer.amount),
                Some(9) => instruction
                    .accounts
                    .get(1)
                    .and_then(|index| keys.get(usize::from(*index)))
                    .is_some_and(|key| *key == sender),
                _ => true,
            }
        } else {
            true
        };
        if !allowed {
            return Err("GUM's Solana transaction asks for control of an account".into());
        }
    }
    Ok((Box::new(transaction), broadcast))
}

fn check_bitcoin(transfer: &Transfer, step: &Value) -> Result<(Box<Psbt>, u64), String> {
    let mismatch = || "GUM's Bitcoin transaction does not match its step".to_string();
    let script = |address: &str| {
        crate::address::bitcoin::parse_address(address).map(|address| address.script_pubkey())
    };
    let bytes = STANDARD
        .decode(text(step, "psbt")?)
        .map_err(|_| mismatch())?;
    let psbt = Psbt::deserialize(&bytes).map_err(|_| mismatch())?;
    let sender = script(&transfer.sender)?;
    let deposit = script(text(step, "to")?)?;
    let amount = u64::try_from(units(step, "amount")?).map_err(|_| mismatch())?;
    let fee = u64::try_from(units(step, "fee")?).map_err(|_| mismatch())?;
    let memo = step
        .get("memo")
        .map(|memo| {
            memo.as_str()
                .and_then(|memo| hex::decode(memo).ok())
                .filter(|memo| memo.len() <= 80)
                .ok_or_else(mismatch)
        })
        .transpose()?;
    let tx = &psbt.unsigned_tx;
    if u128::from(amount) != transfer.amount
        || transfer.token.is_some()
        || deposit == sender
        || !sender.is_p2wpkh()
        || !matches!(tx.version.0, 1 | 2)
        || tx.lock_time != bitcoin::absolute::LockTime::ZERO
        || tx.input.is_empty()
        || tx.input.len() > 100
        || psbt.inputs.len() != tx.input.len()
    {
        return Err(mismatch());
    }
    let mut outpoints = std::collections::HashSet::new();
    let mut spent = 0u64;
    for (input, details) in tx.input.iter().zip(&psbt.inputs) {
        let utxo = details.witness_utxo.as_ref().ok_or_else(mismatch)?;
        let all = bitcoin::EcdsaSighashType::All.into();
        if utxo.script_pubkey != sender
            || input.sequence.is_relative_lock_time()
            || !outpoints.insert(input.previous_output)
            || !details.partial_sigs.is_empty()
            || details.final_script_witness.is_some()
            || details.final_script_sig.is_some()
            || details.sighash_type.is_some_and(|kind| kind != all)
        {
            return Err(mismatch());
        }
        spent = spent
            .checked_add(utxo.value.to_sat())
            .ok_or_else(mismatch)?;
    }
    let (mut payments, mut changes, mut memos, mut paid) = (0, 0, 0, 0u64);
    for output in &tx.output {
        paid = paid
            .checked_add(output.value.to_sat())
            .ok_or_else(mismatch)?;
        if output.script_pubkey == deposit && output.value.to_sat() == amount {
            payments += 1;
        } else if output.script_pubkey == sender {
            changes += 1;
        } else if let Some(memo) = &memo {
            let push =
                bitcoin::script::PushBytesBuf::try_from(memo.clone()).map_err(|_| mismatch())?;
            if output.value.to_sat() != 0
                || output.script_pubkey != bitcoin::ScriptBuf::new_op_return(push)
            {
                return Err(mismatch());
            }
            memos += 1;
        } else {
            return Err(mismatch());
        }
    }
    let size = crate::tx::bitcoin::bitcoin_estimated_vbytes(tx.input.len(), tx.output.len());
    if payments != 1
        || changes > 1
        || memos != usize::from(memo.is_some())
        || spent.checked_sub(paid) != Some(fee)
        || fee > MAX_BITCOIN_FEE
        || fee > size.saturating_mul(MAX_BITCOIN_FEE_RATE)
    {
        return Err(mismatch());
    }
    Ok((Box::new(psbt), fee))
}

fn parse_step(
    transfer: &Transfer,
    raw: &Value,
    deposit: Option<&str>,
    single: bool,
) -> Result<(Action, bool), String> {
    let network = &transfer.network;
    let config = crate::registry::network_by_id(network).ok_or("Unknown source network")?;
    let funding = raw["funding"] == true;
    let action = match text(raw, "kind")? {
        kind @ ("evm" | "evm-approve") if config.kind == "evm" => {
            if raw["chainId"] != config.chain_id()? {
                return Err("GUM step is for another network".into());
            }
            let data = calldata(raw)?;
            let (call, spender) = if kind == "evm-approve" {
                let (to, spender, _) = check_approval(transfer, raw, &data)?;
                (EvmCall { to, value: 0, data }, Some(spender))
            } else {
                let call = EvmCall {
                    to: text(raw, "to")?.to_owned(),
                    value: units(raw, "value")?,
                    data,
                };
                (call, None)
            };
            let gas = raw
                .get("gas")
                .map_or(Ok(0), |_| units(raw, "gas"))
                .and_then(|gas| u64::try_from(gas).map_err(|_| "Invalid gas limit".into()))?;
            Action::Evm { call, spender, gas }
        }
        kind @ ("tron" | "tron-approve") if network == "tron" => {
            let data = calldata(raw)?;
            let memo = raw
                .get("memo")
                .map(|memo| {
                    memo.as_str()
                        .filter(|m| {
                            (2..=512).contains(&m.len())
                                && hex::decode(m).is_ok_and(|bytes| hex::encode(bytes) == *m)
                        })
                        .ok_or("GUM step has an invalid memo")
                })
                .transpose()?;
            let (call, spender) = if kind == "tron-approve" {
                let (to, spender, _) = check_approval(transfer, raw, &data)?;
                (EvmCall { to, value: 0, data }, Some(spender))
            } else {
                let call = EvmCall {
                    to: text(raw, "to")?.to_owned(),
                    value: units(raw, "value")?,
                    data,
                };
                (call, None)
            };
            // A memo may only accompany one plain transfer of the whole amount.
            if memo.is_some() {
                let recipient = match transfer.token {
                    None => call.to.clone(),
                    Some(_) => tron_recipient(&call.data)?,
                };
                if !single
                    || spender.is_some()
                    || deposit.is_some()
                    || !same_call(network, &call, &plain_transfer(transfer, &recipient)?)?
                {
                    return Err("GUM's TRON memo is not on a plain transfer".into());
                }
            }
            let transaction = raw.get("transaction").filter(|t| !t.is_null()).cloned();
            let fee = match &transaction {
                Some(transaction) => {
                    check_tron_transaction(&transfer.sender, &call, memo, transaction)?
                }
                None => MAX_TRON_FEE,
            };
            if memo.is_none() && deposit.is_none() && spender.is_none() {
                check_router_call(transfer, &call)?;
            }
            Action::Tron {
                call,
                spender,
                transaction,
                fee,
            }
        }
        "svm" if network == "solana" => {
            let (transaction, broadcast) = check_solana(transfer, raw)?;
            return Ok((
                Action::Solana {
                    transaction,
                    raw: text(raw, "transaction")?.to_owned(),
                    broadcast,
                },
                true,
            ));
        }
        "bitcoin" if network == "bitcoin" && single => {
            let (psbt, fee) = check_bitcoin(transfer, raw)?;
            return Ok((Action::Bitcoin { psbt, fee }, true));
        }
        "manual" if single => {
            let same = |left: &str, right: &str| {
                if config.kind == "evm" {
                    left.eq_ignore_ascii_case(right)
                } else {
                    left == right
                }
            };
            if units(raw, "amount")? != transfer.amount
                || !same(text(raw, "refundTo")?, &transfer.sender)
                || !deposit.is_some_and(|deposit| raw["to"] == deposit)
            {
                return Err("GUM's deposit does not match the reviewed transfer".into());
            }
            return Ok((Action::Manual, true));
        }
        kind => return Err(format!("GUM step \"{kind}\" is not supported on {network}")),
    };
    Ok((action, funding))
}

fn tron_recipient(data: &[u8]) -> Result<String, String> {
    let word = data
        .get(4..36)
        .filter(|word| word[..12] == [0; 12] && word[12..] != [0; 20])
        .ok_or("Invalid TRON transfer")?;
    let mut bytes = vec![0x41];
    bytes.extend_from_slice(&word[12..]);
    Ok(bs58::encode(bytes).with_check().into_string())
}

/// Checks every step of an order, including finished ones, against the transfer.
pub(super) fn check(transfer: &Transfer, order: &Value) -> Result<Vec<Step>, String> {
    let raw = order["steps"]
        .as_array()
        .filter(|steps| !steps.is_empty() && steps.len() <= MAX_STEPS)
        .ok_or("GUM order has no usable steps")?;
    let deposit = order["deposit"]["address"].as_str();
    if let Some(deposit) = deposit {
        crate::validation::validate_address_for_network(deposit, &transfer.network)?;
    }
    let mut steps = vec![];
    let (mut native, mut approved) = (0u128, 0u128);
    for (index, step) in raw.iter().enumerate() {
        let n = index as u64 + 1;
        // A hand-sent deposit has nothing to report, so it may omit its number.
        if step["n"] != n && !(step["kind"] == "manual" && step.get("n").is_none()) {
            return Err("GUM steps are out of order".into());
        }
        let done = match step["status"].as_str() {
            Some("done") => true,
            Some("pending") => false,
            _ => return Err("GUM step has an unknown status".into()),
        };
        let (action, funding) = parse_step(transfer, step, deposit, raw.len() == 1)?;
        match &action {
            Action::Evm { call, spender, .. } | Action::Tron { call, spender, .. } => {
                native = native
                    .checked_add(call.value)
                    .ok_or("GUM order spends too much")?;
                if spender.is_some() {
                    approved = approved
                        .checked_add(units(step, "amount")?)
                        .ok_or("GUM order approves too much")?;
                }
            }
            _ => {}
        }
        if let Some(deposit) = deposit {
            let exact = raw.len() == 1
                && match &action {
                    Action::Evm { call, spender, .. } | Action::Tron { call, spender, .. } => {
                        spender.is_none()
                            && same_call(
                                &transfer.network,
                                call,
                                &plain_transfer(transfer, deposit)?,
                            )?
                    }
                    Action::Solana {
                        transaction,
                        broadcast,
                        ..
                    } => *broadcast && is_solana_deposit(transfer, deposit, transaction)?,
                    Action::Bitcoin { .. } => step["to"] == deposit && step.get("memo").is_none(),
                    Action::Manual => true,
                };
            if !exact || !funding {
                return Err("GUM's deposit does not match the reviewed transfer".into());
            }
        } else if let Action::Evm {
            call,
            spender: None,
            ..
        } = &action
        {
            check_router_call(transfer, call)?;
        }
        steps.push(Step {
            n,
            done,
            funding,
            exact: deposit.is_some(),
            action,
        });
    }
    if !steps.iter().any(|step| step.funding) {
        return Err("GUM order never moves the funds".into());
    }
    if native > transfer.native_cap() || approved > transfer.amount {
        return Err("GUM order spends more than the reviewed amount".into());
    }
    Ok(steps)
}

#[cfg(test)]
#[path = "../../tests/commands/gum/plan.rs"]
mod tests;
