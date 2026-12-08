import { expect, test } from "bun:test";

import { lowGasWarnings } from "../src/react/lowGas";
import type { Asset } from "../src/types";

const ethereum: Asset = {
  network: "ethereum",
  token_address: null,
  symbol: "ETH",
  name: "Ether",
  balance: "299999999999999",
  decimals: 18,
  price_usd: 0,
  change_24h: 0,
};

test("applies separate thresholds to networks using the same native asset", () => {
  const warnings = lowGasWarnings([ethereum, { ...ethereum, network: "base" }]);
  expect(warnings.has("ethereum")).toBeTrue();
  expect(warnings.has("base")).toBeFalse();
});

test("describes the XRP Ledger warning in terms of account reserves", () => {
  const warnings = lowGasWarnings([
    { ...ethereum, balance: "1999999", decimals: 6, network: "xrpl", symbol: "XRP" },
  ]);
  expect(warnings.get("xrpl")).toContain("Account reserves");
});

test("excludes zero balances, tokens, and balances at the threshold", () => {
  expect(
    lowGasWarnings([
      { ...ethereum, balance: "300000000000000" },
      { ...ethereum, balance: "0", network: "base" },
      { ...ethereum, symbol: "ETH", network: "optimism", token_address: "0x1234" },
    ]).size,
  ).toBe(0);
});
