//! Universal Router 2.1.2 exact-input V3 calls and Permit2 authorization.
use k256::ecdsa::SigningKey;
use serde_json::Value;
use sha3::{Digest, Keccak256};

use crate::tx::evm::{EvmCall, evm_address_word, evm_uint_word};

pub(crate) const PERMIT2: &str = "0x000000000022D473030F116dDEE9F6B43aC78BA3";

const PERMIT_ALLOWANCE_WINDOW: u64 = 30 * 24 * 60 * 60;
const PERMIT_SIGNATURE_WINDOW: u64 = 30 * 60;

pub(crate) fn router(chain: u64) -> Result<&'static str, String> {
    Ok(match chain {
        1 => "0x23617e59A5925b2A4Bf75d73ff6711cD0b29De85",
        10 => "0xC09255D86DB563cBc11C2fCf4a0C512e160111B4",
        56 | 137 => "0xDc264714F68d84CF29BC605589405E78bDBE7C9f",
        143 => "0xa6CE4F10d83dBdDAc17E68e1837ca9cE6a1b596e",
        8453 => "0xd6145b2D3F379919E8CdEda7B97e37c4b2Ca9c40",
        42161 => "0x2d01411773c8C24805306E89A41F7855C3c4Fe65",
        43114 => "0x661E93cca42AfacB172121EF892830cA3b70F08d",
        _ => return Err("Uniswap Universal Router is unavailable on this chain".into()),
    })
}

pub(crate) fn sign_permit(
    permit: &Value,
    key: &SigningKey,
    chain: u64,
    token: &str,
    amount: u128,
    deadline: u64,
    now: u64,
) -> Result<String, String> {
    fn hash(words: &[[u8; 32]]) -> [u8; 32] {
        let mut hash = Keccak256::new();
        for word in words {
            hash.update(word);
        }
        hash.finalize().into()
    }
    let text = |value: &Value| value.as_str().unwrap_or_default().to_owned();
    let domain = &permit["domain"];
    let details = &permit["values"]["details"];
    let values = &permit["values"];
    let read = |value: &Value| {
        value
            .as_u64()
            .map(u128::from)
            .map_or_else(|| crate::tx::relay::integer(value), Ok)
    };
    let permit_chain = read(&domain["chainId"])?;
    let expiration = read(&details["expiration"])?;
    let nonce = read(&details["nonce"])?;
    let signature_deadline = read(&values["sigDeadline"])?;
    let spender = evm_address_word(router(chain)?)?;
    let token = evm_address_word(token)?;
    if permit_chain != u128::from(chain)
        || domain["name"] != "Permit2"
        || evm_address_word(&text(&domain["verifyingContract"]))? != evm_address_word(PERMIT2)?
        || evm_address_word(&text(&values["spender"]))? != spender
        || evm_address_word(&text(&details["token"]))? != token
        || read(&details["amount"])? != amount
        || nonce >= 1 << 48
        || expiration <= u128::from(now)
        || expiration > u128::from(deadline.saturating_add(PERMIT_ALLOWANCE_WINDOW))
        || signature_deadline <= u128::from(now)
        || signature_deadline > u128::from(deadline.saturating_add(PERMIT_SIGNATURE_WINDOW))
    {
        return Err("Uniswap Permit2 data differs from the reviewed trade".into());
    }
    let domain_hash = hash(&[
        Keccak256::digest(b"EIP712Domain(string name,uint256 chainId,address verifyingContract)")
            .into(),
        Keccak256::digest(b"Permit2").into(),
        evm_uint_word(permit_chain),
        evm_address_word(PERMIT2)?,
    ]);
    let details_hash = hash(&[
        Keccak256::digest(
            b"PermitDetails(address token,uint160 amount,uint48 expiration,uint48 nonce)",
        )
        .into(),
        token,
        evm_uint_word(amount),
        evm_uint_word(expiration),
        evm_uint_word(nonce),
    ]);
    let permit_hash = hash(&[
        Keccak256::digest(b"PermitSingle(PermitDetails details,address spender,uint256 sigDeadline)PermitDetails(address token,uint160 amount,uint48 expiration,uint48 nonce)").into(),
        details_hash,
        spender,
        evm_uint_word(signature_deadline),
    ]);
    let digest = Keccak256::new()
        .chain_update([0x19, 0x01])
        .chain_update(domain_hash)
        .chain_update(permit_hash)
        .finalize();
    let (signature, recovery) = key.sign_prehash_recoverable(&digest);
    Ok(format!(
        "0x{}{:02x}",
        hex::encode(signature.to_bytes()),
        recovery.to_byte() + 27
    ))
}

fn word(bytes: &[u8], index: usize) -> Result<[u8; 32], String> {
    bytes
        .chunks_exact(32)
        .nth(index)
        .and_then(|word| word.try_into().ok())
        .ok_or("Malformed Universal Router calldata".into())
}

fn number(bytes: &[u8], index: usize) -> Result<u128, String> {
    let word = word(bytes, index)?;
    if word[..16] != [0; 16] {
        return Err("Universal Router integer exceeds supported range".into());
    }
    Ok(u128::from_be_bytes(word[16..].try_into().unwrap()))
}

fn tail(bytes: &[u8], offset_word: usize, minimum: usize) -> Result<&[u8], String> {
    let offset =
        usize::try_from(number(bytes, offset_word)?).map_err(|_| "Invalid router offset")?;
    if offset < minimum || offset % 32 != 0 {
        return Err("Invalid router offset".into());
    }
    bytes
        .get(offset..)
        .ok_or("Router offset is out of bounds".into())
}

fn dynamic_bytes(bytes: &[u8]) -> Result<&[u8], String> {
    let length = usize::try_from(number(bytes, 0)?).map_err(|_| "Invalid router length")?;
    bytes
        .get(32..)
        .and_then(|tail| tail.get(..length))
        .ok_or("Truncated router bytes".into())
}

pub(crate) struct ReviewedSwap<'a> {
    pub(crate) chain: u64,
    pub(crate) sender: &'a str,
    pub(crate) input: &'a str,
    pub(crate) output: &'a str,
    pub(crate) amount: u128,
    pub(crate) minimum: u128,
    pub(crate) deadline: u64,
}

fn is_router_recipient(recipient: [u8; 32], router: &str) -> Result<bool, String> {
    Ok(recipient == evm_uint_word(2) || recipient == evm_address_word(router)?)
}

/// Allows exact V2/V3 inputs, Permit2 ingress and a final output sweep.
pub(crate) fn verify_call(call: &EvmCall, review: &ReviewedSwap<'_>) -> Result<(), String> {
    let sender = evm_address_word(review.sender)?;
    let input = evm_address_word(review.input)?;
    let output = evm_address_word(review.output)?;
    let selector = Keccak256::digest(b"execute(bytes,bytes[],uint256)");
    if !call.to.eq_ignore_ascii_case(router(review.chain)?)
        || call.value != 0
        || call.data.len() > 65_536
        || call.data.get(..4) != Some(&selector[..4])
        || input == [0; 32]
        || output == [0; 32]
        || input == output
        || review.minimum == 0
    {
        return Err("Unsupported Universal Router transaction".into());
    }
    let body = &call.data[4..];
    let deadline = number(body, 2)?;
    if deadline == 0 || deadline > u128::from(review.deadline) {
        return Err("Universal Router deadline exceeds review".into());
    }
    let commands = dynamic_bytes(tail(body, 0, 96)?)?;
    let inputs = tail(body, 1, 96)?;
    if !(1..=12).contains(&commands.len()) || number(inputs, 0)? != commands.len() as u128 {
        return Err("Unsupported Universal Router command count".into());
    }
    let mut total_input = 0u128;
    let mut router_funded = false;
    let mut minimum = 0u128;
    let mut uses_router_recipient = false;
    let mut swept = false;
    for (index, command) in commands.iter().enumerate() {
        let args = dynamic_bytes(tail(&inputs[32..], index, commands.len() * 32)?)?;
        match command {
            0x0a if index == 0 => {
                if word(args, 0)? != input
                    || number(args, 1)? != review.amount
                    || number(args, 3)? >= 1 << 48
                    || number(args, 2)?
                        > u128::from(review.deadline.saturating_add(PERMIT_ALLOWANCE_WINDOW))
                    || word(args, 4)? != evm_address_word(&call.to)?
                    || number(args, 5)?
                        > u128::from(review.deadline.saturating_add(PERMIT_SIGNATURE_WINDOW))
                {
                    return Err("Universal Router Permit2 authorization changed".into());
                }
            }
            0x02 if index == 0 || (index == 1 && commands[0] == 0x0a) => {
                if word(args, 0)? != input
                    || !is_router_recipient(word(args, 1)?, &call.to)?
                    || number(args, 2)? != review.amount
                {
                    return Err("Uniswap Permit2 transfer differs from the reviewed input".into());
                }
                router_funded = true;
            }
            0x00 | 0x08 => {
                let recipient = word(args, 0)?;
                let router_recipient = is_router_recipient(recipient, &call.to)?;
                if (!router_recipient && recipient != sender && recipient != evm_uint_word(1))
                    || number(args, 4)? != u128::from(!router_funded)
                {
                    return Err("Unexpected Universal Router recipient or payer".into());
                }
                let hops = if *command == 0x00 {
                    let path = dynamic_bytes(tail(args, 3, 192)?)?;
                    if path.len() < 43
                        || (path.len() - 20) % 23 != 0
                        || path[..20] != input[12..]
                        || path[path.len() - 20..] != output[12..]
                    {
                        return Err("Uniswap V3 path changes the selected tokens".into());
                    }
                    (path.len() - 20) / 23
                } else {
                    let path = tail(args, 3, 192)?;
                    let count =
                        usize::try_from(number(path, 0)?).map_err(|_| "Invalid V2 path length")?;
                    if !(2..=32).contains(&count)
                        || word(path, 1)? != input
                        || word(path, count)? != output
                    {
                        return Err("Uniswap V2 path changes the selected tokens".into());
                    }
                    count - 1
                };
                let hop_prices = tail(args, 5, 192)?;
                let price_count = number(hop_prices, 0)?;
                if price_count != 0
                    && (price_count != hops as u128 || hop_prices.len() < (hops + 1) * 32)
                {
                    return Err("Malformed Uniswap per-hop limits".into());
                }
                // Guidestar may spend all tokens the SDK just transferred to the router.
                let mut contract_balance = [0; 32];
                contract_balance[0] = 0x80;
                let spent = if router_funded && word(args, 1)? == contract_balance {
                    review
                        .amount
                        .checked_sub(total_input)
                        .ok_or("Uniswap input exceeds the review")?
                } else {
                    number(args, 1)?
                };
                if spent == 0 {
                    return Err("Uniswap swap cannot spend an unreviewed balance".into());
                }
                total_input = total_input
                    .checked_add(spent)
                    .ok_or("Swap input overflows")?;
                if router_recipient {
                    uses_router_recipient = true;
                } else {
                    minimum = minimum
                        .checked_add(number(args, 2)?)
                        .ok_or("Swap minimum overflows")?;
                }
            }
            0x04 if index + 1 == commands.len() && uses_router_recipient => {
                let recipient = word(args, 1)?;
                if word(args, 0)? != output
                    || (recipient != sender && recipient != evm_uint_word(1))
                {
                    return Err("Uniswap sweep changes the output token or recipient".into());
                }
                minimum = minimum
                    .checked_add(number(args, 2)?)
                    .ok_or("Swap minimum overflows")?;
                swept = true;
            }
            _ => return Err("Unsupported Universal Router command".into()),
        }
    }
    if total_input != review.amount || minimum < review.minimum || (uses_router_recipient && !swept)
    {
        return Err("Universal Router input or minimum output changed".into());
    }
    Ok(())
}

#[cfg(test)]
#[path = "../tests/tx/uniswap_routing.rs"]
pub(crate) mod tests;
