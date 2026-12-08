use serde::{Deserialize, Serialize};
use std::collections::HashSet;

use crate::activity::random_hex;
use crate::registry::network_by_id;
use crate::validation::validate_address_for_network;

const MAX_CONTACTS: usize = 200;
const MAX_CONTACT_ADDRESSES: usize = 16;
const MAX_CONTACT_NAME_CHARS: usize = 48;
const MAX_CONTACT_ADDRESS_CHARS: usize = 256;

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub(crate) struct ContactAddress {
    pub(crate) address: String,
    pub(crate) networks: Vec<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub(crate) struct Contact {
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) addresses: Vec<ContactAddress>,
}

fn clean_contact_name(name: &str) -> Result<String, String> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err("Contact name must not be empty".to_string());
    }
    if trimmed.chars().any(char::is_control) {
        return Err("Contact name must not contain control characters".to_string());
    }
    Ok(trimmed.chars().take(MAX_CONTACT_NAME_CHARS).collect())
}

fn clean_contact_addresses(addresses: Vec<ContactAddress>) -> Result<Vec<ContactAddress>, String> {
    if addresses.is_empty() {
        return Err("A contact needs at least one address".to_string());
    }
    if addresses.len() > MAX_CONTACT_ADDRESSES {
        return Err("A contact has too many addresses".to_string());
    }

    let mut assigned = HashSet::new();
    let mut cleaned = Vec::with_capacity(addresses.len());
    for entry in addresses {
        let address = entry.address.trim();
        if address.is_empty()
            || address.chars().count() > MAX_CONTACT_ADDRESS_CHARS
            || address.chars().any(char::is_whitespace)
        {
            return Err("Contact address is invalid".to_string());
        }
        if entry.networks.is_empty() {
            return Err("Choose at least one network for each contact address".to_string());
        }

        let mut networks = Vec::new();
        for network in entry.networks {
            let network = network.trim();
            if network_by_id(network).is_none() {
                return Err(format!("Unsupported contact network {network}"));
            }
            validate_address_for_network(address, network)?;
            if !assigned.insert(network.to_string()) {
                return Err(format!(
                    "{network} is assigned to more than one contact address"
                ));
            }
            if !networks.iter().any(|existing: &String| existing == network) {
                networks.push(network.to_string());
            }
        }
        cleaned.push(ContactAddress {
            address: address.to_string(),
            networks,
        });
    }
    Ok(cleaned)
}

/// Validates and normalizes a contact, preserving the ID when one is supplied.
pub(crate) fn prepare_contact(
    contacts: &[Contact],
    id: Option<String>,
    name: &str,
    addresses: Vec<ContactAddress>,
) -> Result<Contact, String> {
    let id = id
        .map(|id| id.trim().to_string())
        .filter(|id| !id.is_empty())
        .unwrap_or_else(|| random_hex(8));
    if !contacts.iter().any(|contact| contact.id == id) && contacts.len() >= MAX_CONTACTS {
        return Err("The address book is full".to_string());
    }
    Ok(Contact {
        id,
        name: clean_contact_name(name)?,
        addresses: clean_contact_addresses(addresses)?,
    })
}

/// Inserts or replaces a contact by ID, keeping insertion order for new entries.
pub(crate) fn upsert_contact(contacts: &mut Vec<Contact>, contact: Contact) {
    if let Some(existing) = contacts
        .iter_mut()
        .find(|candidate| candidate.id == contact.id)
    {
        *existing = contact;
    } else {
        contacts.push(contact);
    }
}

#[cfg(test)]
#[path = "tests/contacts.rs"]
mod tests;
