import { expect, test } from "bun:test";

import { networks } from "../src/networks";
import { gumEndpoint, gumStatusText, gumStepText } from "../src/react/GumRoutes";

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
