import { expect, test } from "bun:test";

import { money, shortCrypto } from "../src/format";
import { networks } from "../src/networks";
import { gumAmountText, gumEndpoint, gumStatusText, gumStepText } from "../src/react/GumRoutes";
import type { Asset } from "../src/types";

test("GUM maps wallet networks and preserves token identifiers on either side", () => {
  const supported = new Map([
    ["ethereum", "evm:1"],
    ["base", "evm:8453"],
    ["bnb", "evm:56"],
    ["avalanche_c", "evm:43114"],
    ["arbitrum_one", "evm:42161"],
    ["monad", "evm:143"],
    ["optimism", "evm:10"],
    ["polygon", "evm:137"],
    ["bitcoin", "bitcoin:mainnet"],
    ["solana", "solana:mainnet"],
    ["tron", "tron:mainnet"],
  ]);
  for (const { id } of networks) {
    const chain = supported.get(id);
    expect(gumEndpoint({ network: id, token_address: null })).toEqual(
      chain ? { chain, token: "native" } : null,
    );
    expect(gumEndpoint({ network: id, token_address: "AbC" })).toEqual(
      chain ? { chain, token: "AbC" } : null,
    );
  }
});

test("GUM output shows fiat first and short crypto amounts", () => {
  const asset = {
    symbol: "ETH",
    name: "Ethereum",
    balance: "0",
    decimals: 18,
    price_usd: 2000,
    change_24h: 0,
    network: "ethereum",
    token_address: null,
  } as Asset;
  expect(gumAmountText("1234567891234567891", asset, "EUR", 0.5)).toBe(
    "≈ " + money(1234.567891234568, "EUR") + " · 1.234567 ETH",
  );
  expect(gumAmountText("1500000000000000000", { ...asset, price_usd: 0 }, "EUR", 0.5)).toBe(
    "1.5 ETH",
  );
  expect(shortCrypto("123456789", 18)).toBe("0.0000000001234");
  expect(shortCrypto("1999999999", 9)).toBe("1.999999");
  expect(shortCrypto("2000000", 6)).toBe("2");
  expect(shortCrypto("0", 6)).toBe("0");
});

test("GUM status text separates reports from chain evidence", () => {
  expect(gumStatusText({ status: "dropped" })).toBe(
    "Transaction not seen yet. It may still arrive, reported by GUM",
  );
  expect(
    gumStatusText({
      status: "refunded",
      verified: true,
      refunded: { amount: "1500000", decimals: 6, symbol: "USDC" },
      refundTx: "0xab",
    }),
  ).toBe("Refunded, verified on chain · Returned 1.5 USDC · Refund 0xab");
  expect(gumStatusText({ status: "new_status" })).toBe("new_status, reported by GUM");
});

test("GUM step text names who can spend or receive", () => {
  expect(
    gumStepText({ kind: "evm-approve", label: "Approve USDC", status: "pending", spender: "0x1" }),
  ).toBe("Approve USDC · Spender 0x1");
  expect(gumStepText({ kind: "evm", status: "pending", to: "0x2" })).toBe("evm · To 0x2");
  expect(gumStepText({ kind: "svm", label: "Swap", status: "pending" })).toBe("Swap");
});
