use bitcoin::{Address, Network};
use std::str::FromStr;

/// Parses a standard mainnet Bitcoin recipient address.
pub(crate) fn parse_address(address: &str) -> Result<Address, String> {
    let address = Address::from_str(address)
        .map_err(|_| "Recipient must be a valid Bitcoin address".to_string())?;
    let address = address
        .require_network(Network::Bitcoin)
        .map_err(|_| "Only mainnet Bitcoin recipients are supported".to_string())?;
    if !address.is_spend_standard() {
        return Err("Unsupported Bitcoin recipient address".to_string());
    }
    Ok(address)
}

pub(crate) fn validate_address(address: &str) -> Result<(), String> {
    parse_address(address).map(|_| ())
}
