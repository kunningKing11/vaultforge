import { Button } from "@coinbase/cds-web/buttons";
import { ContentCard } from "@coinbase/cds-web/cards/ContentCard";
import { Checkbox, TextInput } from "@coinbase/cds-web/controls";
import { Icon } from "@coinbase/cds-web/icons/Icon";
import { Grid, HStack, VStack } from "@coinbase/cds-web/layout";
import { Modal, Tooltip } from "@coinbase/cds-web/overlays";
import { Text } from "@coinbase/cds-web/typography";
import { useState } from "react";

import { shortAddress } from "../format";
import { networkById, networkDisplayName, networks } from "../networks";
import type { Contact, ContactInput, Network, NetworkId } from "../types";
import { CdsSelect } from "./CdsSelect";
import { networksForAddress } from "./contacts";
import { ShortcutButton } from "./shortcuts";

const ADDRESS_TYPES: ReadonlyArray<{
  id: string;
  label: string;
  kind: Network["kind"];
  placeholder: string;
  hint: string;
}> = [
  {
    id: "evm",
    label: "Ethereum-compatible (0x)",
    kind: "evm",
    placeholder: "0x1234...",
    hint: "40-hex EVM address starting with 0x",
  },
  {
    id: "bitcoin",
    label: "Bitcoin",
    kind: "bitcoin",
    placeholder: "bc1... / 1... / 3...",
    hint: "Legacy or native SegWit P2WPKH Bitcoin address",
  },
  {
    id: "solana",
    label: "Solana",
    kind: "svm",
    placeholder: "Solana address (base58)",
    hint: "Base58-encoded Solana address",
  },
  {
    id: "filecoin",
    label: "Filecoin",
    kind: "filecoin",
    placeholder: "f1... / f3...",
    hint: "Filecoin mainnet address starting with f",
  },
  {
    id: "injective",
    label: "Injective",
    kind: "injective",
    placeholder: "inj1...",
    hint: "Injective address starting with 'inj1'",
  },
  {
    id: "tron",
    label: "Tron",
    kind: "tron",
    placeholder: "T...",
    hint: "Tron address starting with T",
  },
  {
    id: "xrpl",
    label: "XRP Ledger",
    kind: "xrpl",
    placeholder: "r...",
    hint: "XRP Ledger classic address starting with r",
  },
  {
    id: "zcash",
    label: "Zcash",
    kind: "zcash",
    placeholder: "t1... / t3...",
    hint: "Transparent Zcash address starting with t1 or t3",
  },
];

type DraftEntry = {
  addressType: string;
  address: string;
  networks: NetworkId[];
};

function blankEntry(): DraftEntry {
  return { addressType: "evm", address: "", networks: [] };
}

type Draft = {
  id: string | null;
  name: string;
  entries: DraftEntry[];
};

function blankDraft(): Draft {
  return { id: null, name: "", entries: [blankEntry()] };
}

export function ContactsView({
  busy,
  contacts,
  onDelete,
  skipDeleteConfirmation,
  onSave,
}: {
  busy: boolean;
  contacts: Contact[];
  skipDeleteConfirmation: boolean;
  onDelete: (id: string, skipConfirmation: boolean) => Promise<boolean>;
  onSave: (contact: ContactInput) => Promise<boolean>;
}) {
  const [draft, setDraft] = useState<Draft>(blankDraft);
  const [saving, setSaving] = useState(false);
  const [deleteContactId, setDeleteContactId] = useState<string | null>(null);
  const [dontShowAgain, setDontShowAgain] = useState(false);

  const updateEntry = (index: number, update: (entry: DraftEntry) => DraftEntry) => {
    setDraft((current) => ({
      ...current,
      entries: current.entries.map((entry, position) =>
        position === index ? update(entry) : entry,
      ),
    }));
  };

  const removeEntry = (index: number) => {
    setDraft((current) => ({
      ...current,
      entries: current.entries.filter((_, position) => position !== index),
    }));
  };

  const submit = async () => {
    if (busy || saving || saveDisabledReason) return;
    const name = draft.name.trim();
    const addresses = draft.entries.map(({ address, networks }) => ({
      address: address.trim(),
      networks,
    }));

    setSaving(true);
    const saved = await onSave({ id: draft.id, name, addresses });
    setSaving(false);
    if (saved) setDraft(blankDraft());
  };

  const startEditing = (contact: Contact) => {
    setDraft({
      id: contact.id,
      name: contact.name,
      entries: contact.addresses.map((entry) => ({
        addressType:
          ADDRESS_TYPES.find((type) =>
            entry.networks.some((networkId) => networkById(networkId)?.kind === type.kind),
          )?.id ?? "evm",
        address: entry.address,
        networks: entry.networks,
      })),
    });
  };

  const deleteContact = async (id: string, skipConfirmation = false) => {
    const deleted = await onDelete(id, skipConfirmation);
    if (deleted) setDraft((current) => (current.id === id ? blankDraft() : current));
    return deleted;
  };

  const handleDeleteClick = (contactId: string) => {
    if (skipDeleteConfirmation) {
      void deleteContact(contactId);
    } else {
      setDontShowAgain(false);
      setDeleteContactId(contactId);
    }
  };

  const saveDisabledReason =
    draft.entries.length === 0 || !draft.entries.some((entry) => entry.address.trim())
      ? "Add at least one address"
      : !draft.name.trim()
        ? "Enter a contact name."
        : draft.entries.some((entry) => !entry.address.trim() || entry.networks.length === 0)
          ? "Enter a valid address and select at least one network for each row."
          : null;

  return (
    <VStack gap={3}>
      <ContentCard
        background="bgElevation1"
        borderRadius={400}
        gap={3}
        maxWidth="760px"
        padding={4}
      >
        <VStack gap={1}>
          <Text color="fgMuted" font="label2">
            Address book
          </Text>
          <Text as="h2" font="title1">
            Contacts
          </Text>
          <Text color="fgMuted" font="body">
            Save addresses for people and services. Each address lists the networks it can receive
            on, and contact names are offered while sending on those networks.
          </Text>

          <form
            onSubmit={(event) => {
              event.preventDefault();
              void submit();
            }}
          >
            <VStack gap={2}>
              <TextInput
                label="Contact name"
                onChange={(event) =>
                  setDraft((current) => ({ ...current, name: event.target.value }))
                }
                placeholder="Alice"
                required
                value={draft.name}
                width="100%"
              />

              {draft.entries.map((entry, index) => {
                const type =
                  ADDRESS_TYPES.find(({ id }) => id === entry.addressType) ?? ADDRESS_TYPES[0];
                const compatibleNetworks = networksForAddress(entry.address, type.kind);
                return (
                  <VStack borderedTop gap={2} key={index} paddingTop={2}>
                    <HStack alignItems="flex-end" gap={2}>
                      <CdsSelect
                        label="Address type"
                        onChange={(next) =>
                          updateEntry(index, () => ({ ...blankEntry(), addressType: next }))
                        }
                        options={ADDRESS_TYPES.map((type) => ({
                          label: type.label,
                          value: type.id,
                        }))}
                        value={entry.addressType}
                      />

                      <TextInput
                        label={`Address ${index + 1}`}
                        onChange={(event) => {
                          const address = event.target.value;
                          const compatible = networksForAddress(address, type.kind);
                          updateEntry(index, (current) => ({
                            ...current,
                            address,
                            networks: current.networks.filter((id) => compatible.includes(id)),
                          }));
                        }}
                        placeholder={type.placeholder}
                        required
                        value={entry.address}
                        width="100%"
                      />
                      <Button
                        onClick={() => removeEntry(index)}
                        start={
                          <Icon aria-hidden="true" color="currentColor" name="trashCan" size="s" />
                        }
                        type="button"
                        variant="negative"
                      >
                        Remove
                      </Button>
                    </HStack>
                    {entry.address.trim() && compatibleNetworks.length === 0 && (
                      <Text color="fgNegative" font="body">
                        {type.hint}
                      </Text>
                    )}
                    {compatibleNetworks.length > 0 && (
                      <VStack gap={1}>
                        <Text font="label2">Available on</Text>
                        <Grid columnMin="130px" gap={1}>
                          {networks
                            .filter(({ id }) => compatibleNetworks.includes(id))
                            .map((network) => (
                              <Checkbox
                                checked={entry.networks.includes(network.id)}
                                disabled={draft.entries.some(
                                  (other, position) =>
                                    position !== index && other.networks.includes(network.id),
                                )}
                                key={network.id}
                                onChange={(event) =>
                                  updateEntry(index, (current) => ({
                                    ...current,
                                    networks: event.target.checked
                                      ? [...new Set([...current.networks, network.id])]
                                      : current.networks.filter((id) => id !== network.id),
                                  }))
                                }
                              >
                                {network.nickname ?? network.name}
                              </Checkbox>
                            ))}
                        </Grid>
                      </VStack>
                    )}
                  </VStack>
                );
              })}

              <HStack gap={2}>
                <ShortcutButton
                  shortcut="N"
                  shortcutLabel="Add another address"
                  onClick={() =>
                    setDraft((current) => ({
                      ...current,
                      entries: [...current.entries, blankEntry()],
                    }))
                  }
                  type="button"
                  variant="secondary"
                >
                  Add another address
                </ShortcutButton>
              </HStack>
            </VStack>

            <HStack gap={2} paddingTop={2}>
              {saveDisabledReason ? (
                <Tooltip content={saveDisabledReason}>
                  <span tabIndex={0}>
                    <Button disabled type="submit">
                      {draft.id ? "Save contact" : "Add contact"}
                    </Button>
                  </span>
                </Tooltip>
              ) : (
                <ShortcutButton
                  shortcut="V"
                  shortcutLabel={draft.id ? "Save contact" : "Add contact"}
                  loading={busy || saving}
                  type="submit"
                >
                  {draft.id ? "Save contact" : "Add contact"}
                </ShortcutButton>
              )}
              {draft.id && (
                <Button onClick={() => setDraft(blankDraft())} type="button" variant="secondary">
                  Cancel
                </Button>
              )}
            </HStack>
          </form>
        </VStack>
      </ContentCard>

      <ContentCard
        background="bgElevation1"
        borderRadius={400}
        gap={3}
        maxWidth="760px"
        padding={4}
      >
        <HStack alignItems="center" justifyContent="space-between">
          <Text as="h2" font="title1">
            Saved contacts
          </Text>
          <Text color="fgMuted" font="body">
            {contacts.length} {contacts.length === 1 ? "contact" : "contacts"}
          </Text>
        </HStack>
        {contacts.length === 0 && (
          <Text color="fgMuted" font="body">
            No contacts yet. Add one above to reuse its addresses while sending.
          </Text>
        )}
        {contacts.map((contact) => (
          <VStack borderedTop gap={2} key={contact.id} paddingTop={2}>
            <HStack alignItems="flex-start" justifyContent="space-between">
              <VStack gap={1}>
                <Text font="headline">{contact.name}</Text>
                {contact.addresses.map((entry) => (
                  <VStack gap={0} key={entry.address}>
                    <Text
                      font="body"
                      style={{ fontFamily: "var(--defaultFont-mono)" }}
                      title={entry.address}
                    >
                      {shortAddress(entry.address)}
                    </Text>
                    <Text color="fgMuted" font="body">
                      {entry.networks
                        .map((id) => networkDisplayName(networkById(id)?.id ?? id))
                        .join(", ")}
                    </Text>
                  </VStack>
                ))}
              </VStack>
              <HStack gap={1}>
                <Button disabled={busy} onClick={() => startEditing(contact)} variant="secondary">
                  Edit
                </Button>
                <Button
                  disabled={busy}
                  onClick={() => handleDeleteClick(contact.id)}
                  variant="negative"
                >
                  Delete
                </Button>
              </HStack>
            </HStack>
          </VStack>
        ))}
      </ContentCard>

      {deleteContactId && (
        <Modal
          accessibilityLabel="Delete contact"
          background="bgElevation2"
          borderRadius={400}
          onRequestClose={() => setDeleteContactId(null)}
          padding={4}
          role="alertdialog"
          visible
        >
          <VStack gap={2}>
            <Text as="h2" font="title1">
              Delete contact?
            </Text>
            <Checkbox
              checked={dontShowAgain}
              onChange={(event) => setDontShowAgain(event.target.checked)}
            >
              Don't show again
            </Checkbox>
            <HStack gap={2} justifyContent="flex-end">
              <ShortcutButton
                shortcut="B"
                shortcutLabel="Cancel deletion"
                onClick={() => setDeleteContactId(null)}
                variant="secondary"
              >
                Cancel
              </ShortcutButton>
              <Button
                disabled={busy}
                onClick={async () => {
                  if (await deleteContact(deleteContactId, dontShowAgain)) {
                    setDeleteContactId(null);
                  }
                }}
                variant="negative"
              >
                Delete
              </Button>
            </HStack>
          </VStack>
        </Modal>
      )}
    </VStack>
  );
}
