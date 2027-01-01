use super::*;

fn utxo(owner: u32, value: u64, confirmed: bool) -> Utxo<u32> {
    Utxo {
        txid: format!("{owner}-{value}"),
        vout: 0,
        value,
        confirmed,
        owner,
    }
}

/// A flat fee of ten per input.
fn covers(amount: u64) -> impl Fn(usize, u64) -> bool {
    move |count, total| total >= amount + 10 * count as u64
}

#[test]
fn cached_outputs_expire_and_reject_duplicates() {
    let set = UtxoSet::new(vec![utxo(0, 5, true)]).unwrap();
    assert_eq!(set.fresh(Duration::from_secs(60)).unwrap().len(), 1);
    assert!(set.fresh(Duration::ZERO).is_none());
    assert!(UtxoSet::new(vec![utxo(0, 5, true), utxo(0, 5, true)]).is_err());
}

#[test]
fn earliest_addresses_are_spent_first_and_only_as_needed() {
    let mut utxos = vec![
        utxo(2, 900, true),
        utxo(0, 50, false),
        utxo(1, 200, true),
        utxo(0, 100, true),
        utxo(1, 300, true),
    ];
    sort_by_address(&mut utxos);
    let order: Vec<_> = utxos.iter().map(|u| (u.owner, u.value)).collect();
    assert_eq!(order, [(0, 100), (1, 300), (1, 200), (2, 900), (0, 50)]);
    let count = |amount| covering_count(&utxos, covers(amount)).unwrap();
    assert_eq!(count(90), Some(1));
    assert_eq!(count(91), Some(2));
    assert_eq!(count(600), Some(4));
    assert_eq!(count(5_000), None);
}

#[test]
fn single_address_must_cover_the_amount_alone() {
    let utxos = [
        utxo(0, 100, true),
        utxo(0, 900, false),
        utxo(3, 500, true),
        utxo(1, 150, true),
        utxo(1, 160, true),
    ];
    let owner = |amount| covering_address(&utxos, covers(amount)).unwrap();
    assert_eq!(owner(90), Some(0));
    assert_eq!(owner(290), Some(1));
    assert_eq!(owner(291), Some(3));
    assert_eq!(owner(491), None);
}
