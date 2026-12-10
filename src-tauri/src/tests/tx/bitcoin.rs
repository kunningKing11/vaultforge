use super::{
    bitcoin_auto_utxo_count, bitcoin_estimated_vbytes, bitcoin_min_utxo_count,
    bitcoin_select_coins, bitcoin_select_coins_with_count, bitcoin_signed_transfer,
    bitcoin_spendable_utxos,
};
use crate::derivation::{
    BitcoinAccount, BitcoinKeyOrigin, secp256k1_private_key_from_mnemonic,
    signing_key_from_private_key,
};
use crate::providers::bitcoin::BitcoinUtxo;
use crate::tests::{BITCOIN_TEST_MNEMONIC, bitcoin_test_owner, bitcoin_test_utxo};
use bitcoin::{Address, Network, Transaction, consensus};
use std::str::FromStr;

#[test]
fn auto_bitcoin_selection_uses_more_inputs_at_low_fee_rates() {
    let utxos = vec![
        bitcoin_test_utxo(1, 100_000, true, BitcoinKeyOrigin::external(0)),
        bitcoin_test_utxo(2, 100_000, true, BitcoinKeyOrigin::external(0)),
        bitcoin_test_utxo(3, 100_000, true, BitcoinKeyOrigin::external(0)),
    ];
    let spendable = bitcoin_spendable_utxos(&utxos, 5).unwrap();
    assert_eq!(bitcoin_min_utxo_count(&spendable, 10_000, 5).unwrap(), 1);
    assert_eq!(
        bitcoin_auto_utxo_count(&spendable, 10_000, 5).unwrap(),
        spendable.len()
    );
    assert_eq!(bitcoin_auto_utxo_count(&spendable, 10_000, 100).unwrap(), 1);
}

#[test]
fn bitcoin_change_output_uses_change_branch() {
    let account = BitcoinAccount::from_mnemonic(BITCOIN_TEST_MNEMONIC, "").unwrap();
    let from = account.primary_address().unwrap();
    let change = account.derive_address(BitcoinKeyOrigin::change(3)).unwrap();
    let utxos = vec![bitcoin_test_utxo(
        1,
        50_000,
        true,
        BitcoinKeyOrigin::external(0),
    )];
    let signed = bitcoin_signed_transfer(
        BITCOIN_TEST_MNEMONIC,
        "",
        &from.address,
        "bc1qar0srrr7xfkvy5l643lydnw9re59gtzzwf5mdq",
        10_000,
        &utxos,
        2,
        &change,
        None,
    )
    .unwrap();

    let tx: Transaction = consensus::deserialize(&hex::decode(signed.raw_tx_hex).unwrap()).unwrap();
    let change_script = Address::from_str(&change.address)
        .unwrap()
        .require_network(Network::Bitcoin)
        .unwrap()
        .script_pubkey();
    let receive_script = Address::from_str(&from.address)
        .unwrap()
        .require_network(Network::Bitcoin)
        .unwrap()
        .script_pubkey();
    assert_eq!(tx.output.len(), 2);
    assert_eq!(tx.output[1].script_pubkey, change_script);
    assert_ne!(tx.output[1].script_pubkey, receive_script);
}

#[test]
fn bitcoin_coin_selection_handles_no_change_and_segwit_dust() {
    let amount = 10_000;
    let fee_rate = 2;
    let fee_no_change = bitcoin_estimated_vbytes(1, 1) * fee_rate;
    let fee_with_change = bitcoin_estimated_vbytes(1, 2) * fee_rate;

    let no_change = vec![bitcoin_test_utxo(
        1,
        amount + fee_no_change + 10,
        true,
        BitcoinKeyOrigin::external(0),
    )];
    let (_, fee, change) = bitcoin_select_coins(&no_change, amount, fee_rate).unwrap();
    assert_eq!(fee, fee_no_change + 10);
    assert_eq!(change, 0);

    let exact_dust = vec![bitcoin_test_utxo(
        2,
        amount + fee_with_change + 294,
        true,
        BitcoinKeyOrigin::external(0),
    )];
    let (_, fee, change) = bitcoin_select_coins(&exact_dust, amount, fee_rate).unwrap();
    assert_eq!(fee, fee_with_change);
    assert_eq!(change, 294);
}

#[test]
fn derives_standard_bip84_receive_and_change_addresses() {
    let account = BitcoinAccount::from_mnemonic(BITCOIN_TEST_MNEMONIC, "").unwrap();
    assert_eq!(
        account.primary_address().unwrap().address,
        "bc1qcr8te4kr609gcawutmrza0j4xv80jy8z306fyu"
    );
    assert_eq!(
        account
            .derive_address(BitcoinKeyOrigin::change(0))
            .unwrap()
            .address,
        "bc1q8c6fshw2dlwun7ekn9qwf37cu2rn755upcp6el"
    );
}

#[test]
fn rejects_bitcoin_input_count_outside_available_range() {
    let utxos = vec![
        bitcoin_test_utxo(1, 50_000, true, BitcoinKeyOrigin::external(0)),
        bitcoin_test_utxo(2, 50_000, true, BitcoinKeyOrigin::external(0)),
        bitcoin_test_utxo(3, 50_000, true, BitcoinKeyOrigin::external(0)),
    ];
    let error = bitcoin_select_coins_with_count(&utxos, 60_000, 2, 0).unwrap_err();
    assert!(error.contains("at least one"));
    let error = bitcoin_select_coins_with_count(&utxos, 60_000, 2, 1).unwrap_err();
    assert!(error.contains("At least 2"));
    let error = bitcoin_select_coins_with_count(&utxos, 60_000, 2, 4).unwrap_err();
    assert!(error.contains("Only 3"));
}

#[test]
fn rejects_bitcoin_utxo_with_forged_key_origin() {
    let from = bitcoin_test_owner(BitcoinKeyOrigin::external(0));
    let mut forged = bitcoin_test_utxo(1, 50_000, true, BitcoinKeyOrigin::external(0));
    forged.owner.address = bitcoin_test_owner(BitcoinKeyOrigin::change(0)).address;
    let error = bitcoin_signed_transfer(
        BITCOIN_TEST_MNEMONIC,
        "",
        &from.address,
        "bc1qar0srrr7xfkvy5l643lydnw9re59gtzzwf5mdq",
        10_000,
        &[forged],
        2,
        &from,
        None,
    )
    .err()
    .unwrap();
    assert!(error.contains("does not belong"));
}

#[test]
fn selects_bitcoin_coins_with_change() {
    let utxos = vec![bitcoin_test_utxo(
        1,
        50_000,
        true,
        BitcoinKeyOrigin::external(0),
    )];
    let (selected, fee, change) = bitcoin_select_coins(&utxos, 10_000, 2).unwrap();
    assert_eq!(selected.len(), 1);
    assert_eq!(fee, bitcoin_estimated_vbytes(1, 2) * 2);
    assert_eq!(change, 50_000 - 10_000 - fee);
}

#[test]
fn selects_requested_bitcoin_input_count() {
    let utxos = vec![
        bitcoin_test_utxo(1, 50_000, true, BitcoinKeyOrigin::external(0)),
        bitcoin_test_utxo(2, 50_000, true, BitcoinKeyOrigin::external(0)),
        bitcoin_test_utxo(3, 50_000, true, BitcoinKeyOrigin::external(0)),
    ];
    let (selected, fee, change) = bitcoin_select_coins_with_count(&utxos, 60_000, 2, 2).unwrap();
    assert_eq!(selected.len(), 2);
    assert_eq!(fee, bitcoin_estimated_vbytes(2, 2) * 2);
    assert_eq!(change, 100_000 - 60_000 - fee);
}

#[test]
fn signs_bitcoin_inputs_from_different_bip84_paths() {
    let from = bitcoin_test_owner(BitcoinKeyOrigin::external(0));
    let second_owner = bitcoin_test_owner(BitcoinKeyOrigin::change(1));
    let utxos = vec![
        bitcoin_test_utxo(1, 6_000, true, BitcoinKeyOrigin::external(0)),
        bitcoin_test_utxo(2, 5_000, true, BitcoinKeyOrigin::change(1)),
    ];
    let signed = bitcoin_signed_transfer(
        BITCOIN_TEST_MNEMONIC,
        "",
        &from.address,
        "bc1qar0srrr7xfkvy5l643lydnw9re59gtzzwf5mdq",
        10_000,
        &utxos,
        2,
        &from,
        None,
    )
    .unwrap();

    let raw = signed.raw_tx_hex;
    for owner in [&from, &second_owner] {
        let private_key = secp256k1_private_key_from_mnemonic(
            BITCOIN_TEST_MNEMONIC,
            "",
            &owner.origin.derivation_path(),
        )
        .unwrap();
        let public_key = signing_key_from_private_key(&private_key)
            .unwrap()
            .verifying_key()
            .to_sec1_point(true);
        assert!(raw.contains(&hex::encode(public_key.as_bytes())));
    }
    assert_eq!(signed.post_balance, 11_000 - 10_000 - signed.fee_sats);
}

#[test]
fn signs_bitcoin_p2wpkh_transfer() {
    let from = bitcoin_test_owner(BitcoinKeyOrigin::external(0));
    let utxos = vec![bitcoin_test_utxo(
        1,
        50_000,
        true,
        BitcoinKeyOrigin::external(0),
    )];
    let signed = bitcoin_signed_transfer(
        BITCOIN_TEST_MNEMONIC,
        "",
        &from.address,
        "bc1qar0srrr7xfkvy5l643lydnw9re59gtzzwf5mdq",
        10_000,
        &utxos,
        2,
        &from,
        None,
    )
    .unwrap();

    assert_eq!(signed.txid.len(), 64);
    assert!(signed.raw_tx_hex.starts_with("020000000001"));
    assert!(!signed.first_signature_hex.is_empty());
    assert_eq!(signed.fee_sats, bitcoin_estimated_vbytes(1, 2) * 2);
    assert_eq!(signed.post_balance, 50_000 - 10_000 - signed.fee_sats);
}

#[test]
fn signs_bitcoin_p2wpkh_transfer_with_passphrase() {
    let passphrase = "TREZOR";
    let account = BitcoinAccount::from_mnemonic(BITCOIN_TEST_MNEMONIC, passphrase).unwrap();
    let owner = account.primary_address().unwrap();
    let utxo = BitcoinUtxo {
        txid: "01".repeat(32),
        vout: 0,
        value: 50_000,
        confirmed: true,
        owner: owner.clone(),
    };
    let recipient = "bc1qar0srrr7xfkvy5l643lydnw9re59gtzzwf5mdq";
    assert!(
        bitcoin_signed_transfer(
            BITCOIN_TEST_MNEMONIC,
            passphrase,
            &owner.address,
            recipient,
            10_000,
            std::slice::from_ref(&utxo),
            2,
            &owner,
            None,
        )
        .is_ok()
    );
    assert!(
        bitcoin_signed_transfer(
            BITCOIN_TEST_MNEMONIC,
            "",
            &owner.address,
            recipient,
            10_000,
            &[utxo],
            2,
            &owner,
            None,
        )
        .is_err()
    );
}
