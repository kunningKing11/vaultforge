use crate::dto::{Activity, ActivityEventDetail};
use chrono::Utc;
use rand::RngExt;
use sha2::{Digest, Sha256};

/// Creates a local event whose details are supplied by its producer.
pub(crate) fn activity_event(
    kind: &str,
    title: &str,
    subtitle: &str,
    event_details: Vec<ActivityEventDetail>,
) -> Activity {
    Activity {
        event_details,
        asset: None,
        counter_asset: None,
        id: random_hex(8),
        kind: kind.to_string(),
        title: title.to_string(),
        subtitle: subtitle.to_string(),
        amount: String::new(),
        status: String::new(),
        timestamp: Utc::now().to_rfc3339(),
        hash: String::new(),
        from: None,
        to: None,
        network: None,
        payload_hash: None,
        signature: None,
        fee: None,
        tx_status: None,
    }
}

#[cfg(test)]
pub(crate) fn activity(kind: &str, title: &str, subtitle: &str, amount: &str) -> Activity {
    let mut entry = activity_event(kind, title, subtitle, Vec::new());
    entry.amount = amount.to_string();
    entry.status = "confirmed".to_string();
    entry.hash = format!("0x{}", random_hex(32));
    entry
}

pub(crate) fn hash_secret(value: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(value.as_bytes());
    hex::encode(hasher.finalize())
}

pub(crate) fn random_hex(bytes: usize) -> String {
    let mut rng = rand::rng();
    let data: Vec<u8> = (0..bytes).map(|_| rng.random()).collect();
    hex::encode(data)
}

pub(crate) fn short_address(address: &str) -> String {
    if address.len() <= 14 {
        return address.to_string();
    }
    format!("{}...{}", &address[..8], &address[address.len() - 6..])
}
