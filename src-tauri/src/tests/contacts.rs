use super::{ContactAddress, prepare_contact, upsert_contact};

fn evm_address() -> String {
    format!("0x{}", "11".repeat(20))
}

fn contact_address() -> ContactAddress {
    ContactAddress {
        address: evm_address(),
        networks: vec!["ethereum".to_string(), "base".to_string()],
    }
}

#[test]
fn accepts_evm_addresses_on_multiple_evm_networks() {
    let contact = prepare_contact(&[], None, " Alice ", vec![contact_address()]).unwrap();
    assert_eq!(contact.name, "Alice");
    assert_eq!(contact.addresses[0].networks, ["ethereum", "base"]);
    assert_eq!(contact.id.len(), 16);
}

#[test]
fn keeps_existing_id_when_updating() {
    let original = prepare_contact(&[], None, "Alice", vec![contact_address()]).unwrap();
    let mut contacts = vec![original.clone()];
    let updated = prepare_contact(
        &contacts,
        Some(original.id.clone()),
        "Alice Smith",
        vec![contact_address()],
    )
    .unwrap();
    upsert_contact(&mut contacts, updated);
    assert_eq!(contacts.len(), 1);
    assert_eq!(contacts[0].name, "Alice Smith");
}

#[test]
fn rejects_addresses_invalid_for_the_selected_network() {
    let error = prepare_contact(
        &[],
        None,
        "Alice",
        vec![ContactAddress {
            address: "not-an-address".to_string(),
            networks: vec!["ethereum".to_string()],
        }],
    )
    .unwrap_err();
    assert!(error.contains("address"));
}

#[test]
fn rejects_duplicate_network_assignment() {
    let error = prepare_contact(
        &[],
        None,
        "Alice",
        vec![
            contact_address(),
            ContactAddress {
                address: format!("0x{}", "22".repeat(20)),
                networks: vec!["base".to_string()],
            },
        ],
    )
    .unwrap_err();
    assert!(error.contains("base"));
}

#[test]
fn rejects_empty_names_and_networks() {
    assert!(prepare_contact(&[], None, "  ", vec![contact_address()]).is_err());
    assert!(
        prepare_contact(
            &[],
            None,
            "Alice",
            vec![ContactAddress {
                address: evm_address(),
                networks: vec![],
            }],
        )
        .is_err()
    );
}
