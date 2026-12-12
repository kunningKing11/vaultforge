import { describe, expect, test } from "bun:test";

import {
  assetSelectOptions,
  nativeMaxReserveNote,
  resolveMaxAmount,
} from "../src/react/TransferFields";
import type { Asset } from "../src/types";

const baseEth: Asset = {
  network: "base",
  token_address: null,
  symbol: "ETH",
  name: "Ether",
  balance: "1000000000000000000",
  decimals: 18,
  price_usd: 3000,
  change_24h: 0,
};

const baseUsdc: Asset = {
  network: "base",
  token_address: "0x833589fCD6eDb6E08f4c7C32D4f71b54bdA02913",
  symbol: "USDC",
  name: "USD Coin",
  balance: "2500000",
  decimals: 6,
  price_usd: 1,
  change_24h: 0,
};

describe("shared transfer fields", () => {
  test("describes native fee, rent, and reserve requirements per network", () => {
    expect(nativeMaxReserveNote("ethereum")).toBe("Max reserves the estimated network fee.");
    expect(nativeMaxReserveNote("solana")).toBe(
      "Max reserves the estimated network fee and account rent.",
    );
    expect(nativeMaxReserveNote("xrpl")).toBe(
      "Max reserves the estimated network fee and account reserve.",
    );
  });

  test("disambiguates duplicate asset labels using token identifiers", () => {
    const second: Asset = {
      ...baseUsdc,
      token_address: "0x2222222222222222222222222222222222222222",
    };
    const options = assetSelectOptions([baseUsdc, second], false);
    expect(options[0]?.label).toContain(baseUsdc.token_address!);
    expect(options[1]?.label).toContain(second.token_address!);
  });

  test("resolves token and native max amounts consistently", async () => {
    expect(
      await resolveMaxAmount({
        asset: baseUsdc,
        resolveNativeMax: async () => "0",
      }),
    ).toBe("2.5");
    expect(
      await resolveMaxAmount({
        asset: baseEth,
        resolveNativeMax: async () => "990000000000000000",
      }),
    ).toBe("0.99");
    await expect(
      resolveMaxAmount({
        asset: { ...baseUsdc, balance: "0" },
        resolveNativeMax: async () => "0",
      }),
    ).rejects.toThrow("No balance is available.");
  });
});
