import { describe, expect, test } from "bun:test";

import {
  contactAddressForNetwork,
  contactsForNetwork,
  looksLikeAddressPrefix,
  networksForAddress,
} from "../src/react/contacts";
import type { Contact } from "../src/types";

const evmAddress = `0x${"11".repeat(20)}`;
const secondEvmAddress = `0x${"22".repeat(20)}`;
const solanaAddress = "So11111111111111111111111111111111111111112";

const contact: Contact = {
  id: "alice",
  name: "Alice",
  addresses: [{ address: evmAddress, networks: ["ethereum", "base"] }],
};

const solanaContact: Contact = {
  id: "bob",
  name: "Bob",
  addresses: [{ address: solanaAddress, networks: ["solana"] }],
};

describe("contact address helpers", () => {
  test("associates a Solana address only with Solana", () => {
    expect(networksForAddress(solanaAddress, "svm")).toEqual(["solana"]);
  });

  test("associates an EVM address with every EVM network", () => {
    expect(networksForAddress(evmAddress, "evm")).toEqual([
      "arbitrum_one",
      "avalanche_c",
      "base",
      "bnb",
      "ethereum",
      "monad",
      "optimism",
      "polygon",
    ]);
  });

  test("detects address prefixes for the selected chain", () => {
    expect(looksLikeAddressPrefix("0", "ethereum")).toBeTrue();
    expect(looksLikeAddressPrefix("bc", "bitcoin")).toBeTrue();
    expect(looksLikeAddressPrefix("So1", "solana")).toBeTrue();
    expect(looksLikeAddressPrefix("Alice", "solana")).toBeFalse();
    expect(looksLikeAddressPrefix("0x1234", "ethereum")).toBeTrue();
    expect(looksLikeAddressPrefix("alice", "ethereum")).toBeFalse();
  });

  test("does not guess a kind for incomplete addresses", () => {
    expect(networksForAddress("0x1234", "evm")).toEqual([]);
    expect(networksForAddress("not an address", "evm")).toEqual([]);
  });

  test("keeps overlapping address formats tied to the selected type", () => {
    const tronAddress = "T" + "1".repeat(33);
    expect(networksForAddress(tronAddress, "tron")).toEqual(["tron"]);
    expect(networksForAddress(tronAddress, "svm")).toEqual(["solana"]);
    expect(networksForAddress(tronAddress, "evm")).toEqual([]);
  });
});

describe("contact selection", () => {
  test("matches names case-insensitively and sorts by name", () => {
    const zed: Contact = {
      id: "zed",
      name: "Zed",
      addresses: [{ address: secondEvmAddress, networks: ["ethereum"] }],
    };
    expect(contactsForNetwork([zed, contact], "ethereum", "e")).toEqual([contact, zed]);
  });

  test("resolves the contact address for a network", () => {
    expect(contactAddressForNetwork(contact, "base")).toBe(evmAddress);
    expect(contactAddressForNetwork(contact, "solana")).toBeNull();
  });

  test("returns no contacts for an unmatched name", () => {
    expect(contactsForNetwork([contact], "ethereum", "nobody")).toEqual([]);
  });

  test("returns only contacts that accept the selected network", () => {
    expect(contactsForNetwork([contact, solanaContact], "ethereum", "a")).toEqual([contact]);
    expect(contactsForNetwork([contact, solanaContact], "base", "bob")).toEqual([]);
  });
});
