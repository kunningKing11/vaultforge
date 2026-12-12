import { describe, expect, test } from "bun:test";

import {
  donationDraftForNetwork,
  donationNetworkIds,
  donationPlaceholders,
  donationRecipientForNetwork,
  isDonationAddressPlaceholder,
} from "../src/donations";
import { networks } from "../src/networks";

describe("donation recipients", () => {
  test("builds a draft with the configured recipient", () => {
    const recipient = donationRecipientForNetwork("bitcoin");
    if (!recipient) throw new Error("Bitcoin donation recipient is missing");
    const draft = donationDraftForNetwork("bitcoin", []);
    expect(draft.network).toBe("bitcoin");
    expect(draft.to).toBe(recipient.address);
  });
  test("detects placeholder donation addresses", () => {
    expect(isDonationAddressPlaceholder("REPLACE_WITH_EVM_DONATION_ADDRESS")).toBe(true);
    expect(isDonationAddressPlaceholder("bc1qexample")).toBe(false);
  });
  test("lists all enabled networks with configured chain-family recipients", () => {
    const allIds = networks.map((network) => network.id);
    expect(donationNetworkIds(allIds)).toEqual(allIds);
  });
  test("shares the EVM placeholder across all EVM networks", () => {
    for (const id of ["arbitrum_one", "base", "ethereum", "optimism", "polygon"] as const) {
      expect(donationRecipientForNetwork(id)?.address).toBe(donationPlaceholders.evm.address);
    }
  });
});
