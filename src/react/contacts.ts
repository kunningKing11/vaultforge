import { networkById, networks } from "../networks";
import type { Contact, Network, NetworkId } from "../types";

const addressPatterns: Partial<Record<Network["kind"], RegExp>> = {
  evm: /^0x[0-9a-fA-F]{40}$/,
  bitcoin: /^(bc1q[02-9ac-hj-np-z]{38}|[13][1-9A-HJ-NP-Za-km-z]{25,34})$/,
  filecoin: /^f(?:0[0-9]+|[1-3][a-z2-7]+|4[0-9]+f[a-z2-7]+)$/,
  injective: /^inj1[02-9ac-hj-np-z]{38}$/i,
  zcash: /^t[13][1-9A-HJ-NP-Za-km-z]{33}$/,
  tron: /^T[1-9A-HJ-NP-Za-km-z]{33}$/,
  xrpl: /^r[1-9A-HJ-NP-Za-km-z]{24,34}$/,
  svm: /^[1-9A-HJ-NP-Za-km-z]{32,44}$/,
};

export function networksForAddress(address: string, kind: Network["kind"]): NetworkId[] {
  return addressPatterns[kind]?.test(address.trim())
    ? networks.filter((network) => network.kind === kind).map((network) => network.id)
    : [];
}

export function looksLikeAddressPrefix(value: string, networkId: NetworkId): boolean {
  const text = value.trim();
  if (!text) return false;
  switch (networkById(networkId)?.kind) {
    case "evm":
      return /^(0|0x[0-9a-fA-F]{0,40})$/.test(text);
    case "bitcoin":
      return /^(b|bc|bc1|bc1q[02-9ac-hj-np-z]{0,38}|[13][1-9A-HJ-NP-Za-km-z]{0,34})$/.test(text);
    case "filecoin":
      return /^f(?:0[0-9]*|[1-3][a-z2-7]*|4[0-9]*(?:f[a-z2-7]*)?)?$/.test(text);
    case "injective":
      return /^(i|in|inj|inj1[02-9ac-hj-np-z]{0,38})$/i.test(text);
    case "zcash":
      return /^t(?:[13][1-9A-HJ-NP-Za-km-z]{0,33})?$/.test(text);
    case "tron":
      return /^T[1-9A-HJ-NP-Za-km-z]{0,33}$/.test(text);
    case "xrpl":
      return /^r[1-9A-HJ-NP-Za-km-z]{0,34}$/.test(text);
    case "svm":
      return /^[1-9A-HJ-NP-Za-km-z]{1,44}$/.test(text);
    default:
      return false;
  }
}

/** Returns the contact address enabled for a network, if the contact supports it. */
export function contactAddressForNetwork(contact: Contact, networkId: NetworkId): string | null {
  return contact.addresses.find((entry) => entry.networks.includes(networkId))?.address ?? null;
}

/** Name matches that can receive on the selected network, ordered by name. */
export function contactsForNetwork(
  contacts: readonly Contact[],
  networkId: NetworkId,
  query: string,
): Contact[] {
  const needle = query.trim().toLowerCase();
  if (!needle) return [];
  return contacts
    .filter((contact) => contactAddressForNetwork(contact, networkId) !== null)
    .filter((contact) => contact.name.toLowerCase().includes(needle))
    .sort((left, right) => left.name.localeCompare(right.name));
}
