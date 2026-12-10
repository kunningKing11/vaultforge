use super::{PERMIT2, ReviewedSwap, router, sign_permit, verify_call};
use crate::tx::evm::{EvmCall, evm_address_word, evm_uint_word};
use serde_json::json;
use sha3::{Digest, Keccak256};

const SENDER: &str = "0x1111111111111111111111111111111111111111";
const INPUT: &str = "0x2222222222222222222222222222222222222222";
const OUTPUT: &str = "0x3333333333333333333333333333333333333333";
const DEADLINE: u64 = 2_000_000_000;

fn bytes(value: &[u8]) -> Vec<u8> {
    let mut encoded = evm_uint_word(value.len() as u128).to_vec();
    encoded.extend(value);
    encoded.resize(32 + value.len().next_multiple_of(32), 0);
    encoded
}

fn swap_input(tokens: (&str, &str), recipient: [u8; 32], spend: u128, minimum: u128) -> Vec<u8> {
    let mut path = evm_address_word(tokens.0).unwrap()[12..].to_vec();
    path.extend([0, 0x01, 0xf4]);
    path.extend(&evm_address_word(tokens.1).unwrap()[12..]);
    let path = bytes(&path);
    let mut args = [
        recipient,
        evm_uint_word(spend),
        evm_uint_word(minimum),
        evm_uint_word(192),
        evm_uint_word(1),
        evm_uint_word((192 + path.len()) as u128),
    ]
    .concat();
    args.extend(path);
    args.extend(evm_uint_word(0)); // Empty per-hop prices.
    args
}

fn execute(commands: &[u8], inputs: &[Vec<u8>], deadline: u64) -> EvmCall {
    let mut data = Keccak256::digest(b"execute(bytes,bytes[],uint256)")[..4].to_vec();
    let commands = bytes(commands);
    data.extend(evm_uint_word(96));
    data.extend(evm_uint_word((96 + commands.len()) as u128));
    data.extend(evm_uint_word(deadline.into()));
    data.extend(commands);
    data.extend(evm_uint_word(inputs.len() as u128));
    let mut offset = inputs.len() * 32;
    let encoded = inputs.iter().map(|arg| bytes(arg)).collect::<Vec<_>>();
    for arg in &encoded {
        data.extend(evm_uint_word(offset as u128));
        offset += arg.len();
    }
    for arg in encoded {
        data.extend(arg);
    }
    EvmCall {
        to: router(8453).unwrap().into(),
        data,
        value: 0,
    }
}

pub(crate) fn fixture_swap(
    sender: &str,
    input: &str,
    output: &str,
    amount: u128,
    minimum: u128,
    deadline: u64,
    signature: &str,
) -> serde_json::Value {
    let permit_signature = hex::decode(signature.strip_prefix("0x").unwrap()).unwrap();
    let mut permit = [
        evm_address_word(input).unwrap(),
        evm_uint_word(amount),
        evm_uint_word(deadline.into()),
        evm_uint_word(0),
        evm_address_word(router(8453).unwrap()).unwrap(),
        evm_uint_word(deadline.into()),
        evm_uint_word(224),
    ]
    .concat();
    permit.extend(bytes(&permit_signature));
    let ingress = [
        evm_address_word(input).unwrap(),
        evm_uint_word(2),
        evm_uint_word(amount),
    ]
    .concat();
    let mut swap = swap_input((input, output), evm_uint_word(2), amount, 0);
    swap[32..64].fill(0);
    swap[32] = 0x80; // Spend the router-funded input balance.
    swap[128..160].fill(0); // The router, rather than the wallet, pays the pool.
    let sweep = [
        evm_address_word(output).unwrap(),
        evm_address_word(sender).unwrap(),
        evm_uint_word(minimum),
    ]
    .concat();
    let call = execute(
        &[0x0a, 0x02, 0x00, 0x04],
        &[permit, ingress, swap, sweep],
        deadline,
    );
    json!({"swap": {"chainId": 8453, "from": sender, "to": call.to, "data": format!("0x{}", hex::encode(call.data)), "value":"0"}})
}

#[test]
fn accepts_split_v3_input_and_final_output_sweep() {
    let review = ReviewedSwap {
        chain: 8453,
        sender: SENDER,
        input: INPUT,
        output: OUTPUT,
        amount: 100,
        minimum: 200,
        deadline: DEADLINE,
    };
    let sweep = [
        evm_address_word(OUTPUT).unwrap(),
        evm_address_word(SENDER).unwrap(),
        evm_uint_word(200),
    ]
    .concat();
    let a = swap_input((INPUT, OUTPUT), evm_uint_word(2), 60, 0);
    let b = swap_input((INPUT, OUTPUT), evm_uint_word(2), 40, 0);
    let good = execute(&[0, 0, 4], &[a.clone(), b.clone(), sweep.clone()], DEADLINE);
    assert!(verify_call(&good, &review).is_ok());
    assert!(
        verify_call(
            &execute(&[0, 0], &[a.clone(), b.clone()], DEADLINE),
            &review
        )
        .is_err()
    );
    assert!(verify_call(&execute(&[0, 0, 0x84], &[a, b, sweep], DEADLINE), &review).is_err());
}

#[test]
fn binds_permit2_spender_token_chain_and_exact_amount() {
    let key = crate::derivation::signing_key_from_private_key(&[1; 32]).unwrap();
    let permit = json!({
        "domain": {"name": "Permit2", "chainId": 8453, "verifyingContract": PERMIT2},
        "values": {
            "details": {"token": INPUT, "amount": "100", "expiration": DEADLINE, "nonce": "0"},
            "sigDeadline": DEADLINE - 1,
            "spender": router(8453).unwrap(),
        },
    });
    let sign = |value: &serde_json::Value| {
        sign_permit(value, &key, 8453, INPUT, 100, DEADLINE, DEADLINE - 10)
    };
    assert_eq!(sign(&permit).unwrap().len(), 132);
    for (field, value) in [
        ("token", json!(OUTPUT)),
        ("amount", json!("101")),
        ("expiration", json!(DEADLINE + 31 * 24 * 60 * 60)),
    ] {
        let mut tampered = permit.clone();
        tampered["values"]["details"][field] = value;
        assert!(sign(&tampered).is_err());
    }
    let mut tampered = permit.clone();
    tampered["values"]["spender"] = json!(SENDER);
    assert!(sign(&tampered).is_err());
    tampered = permit;
    tampered["domain"]["chainId"] = json!(1);
    assert!(sign(&tampered).is_err());
}

#[test]
fn rejects_another_recipient_excess_input_and_lower_minimum() {
    let review = ReviewedSwap {
        chain: 8453,
        sender: SENDER,
        input: INPUT,
        output: OUTPUT,
        amount: 100,
        minimum: 200,
        deadline: DEADLINE,
    };
    for (recipient, spend, minimum, valid) in [
        (SENDER, 100, 200, true),
        (OUTPUT, 100, 200, false),
        (SENDER, 101, 200, false),
        (SENDER, 100, 199, false),
    ] {
        let call = execute(
            &[0],
            &[swap_input(
                (INPUT, OUTPUT),
                evm_address_word(recipient).unwrap(),
                spend,
                minimum,
            )],
            DEADLINE,
        );
        assert_eq!(verify_call(&call, &review).is_ok(), valid);
    }
}
