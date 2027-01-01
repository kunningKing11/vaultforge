//! Unspent outputs shared by every chain that has them. `O` is the chain's own
//! address type. It sorts in derivation order, earliest receive address first.
use std::{
    collections::HashSet,
    time::{Duration, Instant},
};

#[derive(Clone, Debug)]
pub(crate) struct Utxo<O> {
    pub(crate) txid: String,
    pub(crate) vout: u32,
    pub(crate) value: u64,
    pub(crate) confirmed: bool,
    pub(crate) owner: O,
}

/// How a transfer picks its inputs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum UtxoOrder {
    /// As many as needed, working up from the earliest address.
    EarliestAddress,
    LargestFirst,
}

/// Outputs read together with the balances. Good for quotes and previews.
/// Signing must read the outputs again.
#[derive(Clone, Debug)]
pub(crate) struct UtxoSet<O> {
    utxos: Vec<Utxo<O>>,
    read_at: Instant,
}

impl<O> UtxoSet<O> {
    pub(crate) fn new(utxos: Vec<Utxo<O>>) -> Result<Self, String> {
        let mut seen = HashSet::new();
        if !utxos
            .iter()
            .all(|utxo| seen.insert((utxo.txid.as_str(), utxo.vout)))
        {
            return Err("The provider returned a duplicate UTXO".to_string());
        }
        Ok(Self {
            utxos,
            read_at: Instant::now(),
        })
    }

    pub(crate) fn fresh(&self, max_age: Duration) -> Option<&[Utxo<O>]> {
        (self.read_at.elapsed() < max_age).then_some(self.utxos.as_slice())
    }

    pub(crate) fn into_utxos(self) -> Vec<Utxo<O>> {
        self.utxos
    }
}

/// Confirmed outputs first, then by address, then largest first.
pub(crate) fn sort_by_address<O: Ord>(utxos: &mut [Utxo<O>]) {
    utxos.sort_by(|a, b| {
        b.confirmed
            .cmp(&a.confirmed)
            .then_with(|| a.owner.cmp(&b.owner))
            .then(b.value.cmp(&a.value))
            .then_with(|| a.txid.cmp(&b.txid))
            .then(a.vout.cmp(&b.vout))
    });
}

/// Smallest number of leading outputs that `covers(count, total)` accepts.
/// The chain's fee rules live in `covers`.
pub(crate) fn covering_count<'a, O: 'a>(
    utxos: impl IntoIterator<Item = &'a Utxo<O>>,
    covers: impl Fn(usize, u64) -> bool,
) -> Result<Option<usize>, String> {
    let mut total = 0u64;
    for (index, utxo) in utxos.into_iter().enumerate() {
        total = total
            .checked_add(utxo.value)
            .ok_or_else(|| "Selected UTXO value overflowed".to_string())?;
        if covers(index + 1, total) {
            return Ok(Some(index + 1));
        }
    }
    Ok(None)
}

/// Earliest address whose own confirmed outputs are enough, for providers that
/// only spend from one address.
pub(crate) fn covering_address<O: Ord + Clone>(
    utxos: &[Utxo<O>],
    covers: impl Fn(usize, u64) -> bool,
) -> Result<Option<O>, String> {
    let mut owners: Vec<&O> = utxos.iter().map(|utxo| &utxo.owner).collect();
    owners.sort();
    owners.dedup();
    for owner in owners {
        let own = utxos
            .iter()
            .filter(|utxo| utxo.confirmed && &utxo.owner == owner);
        if covering_count(own, &covers)?.is_some() {
            return Ok(Some(owner.clone()));
        }
    }
    Ok(None)
}

#[cfg(test)]
#[path = "tests/utxo.rs"]
mod tests;
