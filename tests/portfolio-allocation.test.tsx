import { describe, expect, test } from "bun:test";

import { ThemeProvider } from "@coinbase/cds-web/system/ThemeProvider";
import { defaultTheme } from "@coinbase/cds-web/themes/defaultTheme";
import { renderToStaticMarkup } from "react-dom/server";

import type { AssetGroup } from "../src/react/assetGroups";
import { PortfolioAllocation } from "../src/react/PortfolioAllocation";
import type { Asset } from "../src/types";

function group(symbol: string, valueUsd: number): AssetGroup {
  const asset: Asset = {
    balance: "1",
    change_24h: 0,
    decimals: 0,
    name: symbol,
    network: "ethereum",
    price_usd: valueUsd,
    symbol,
    token_address: null,
  };
  return { id: symbol, asset, members: [asset], valueUsd };
}

function render(groups: AssetGroup[]) {
  return renderToStaticMarkup(
    <ThemeProvider activeColorScheme="dark" theme={defaultTheme}>
      <PortfolioAllocation
        fiatCurrency="USD"
        groups={groups}
        usdExchangeRate={1}
        useCryptoSymbols={false}
      />
    </ThemeProvider>,
  );
}

describe("portfolio allocation", () => {
  test("draws shares from positive priced balances", () => {
    const markup = render([group("ETH", 300), group("USDC", 100), group("Unpriced", 0)]);
    expect(markup).toContain("conic-gradient(");
    expect(markup).toContain("75%");
    expect(markup).toContain("25%");
    expect(markup).not.toContain("Unpriced");
  });

  test("groups the remainder after every qualifying asset", () => {
    const groups = [
      ...Array.from({ length: 8 }, (_, index) => group(`Large ${index}`, 12)),
      ...Array.from({ length: 12 }, (_, index) => group(`Small ${index}`, 0.5)),
    ];
    const markup = render(groups);
    expect(markup).toContain("Large 7");
    expect(markup).toContain("Other (12)");
    expect(markup).not.toContain("Small 11");
  });

  test("includes every asset at or above two percent", () => {
    const groups = Array.from({ length: 10 }, (_, index) => group(`Asset ${index}`, 10));
    const markup = render(groups);
    expect(markup).toContain("Asset 9");
    expect(markup).not.toContain("Other (");
  });

  test("shows at least five assets before grouping the remainder", () => {
    const groups = Array.from({ length: 60 }, (_, index) => group(`Asset ${index}`, 1));
    const markup = render(groups);
    expect(markup).toContain("Asset 4");
    expect(markup).toContain("Other (55)");
    expect(markup).not.toContain("Asset 59");
  });

  test("shows the empty state when assets have no price", () => {
    const markup = render([group("ETH", 0)]);
    expect(markup).toContain("No priced assets to chart.");
    expect(markup).not.toContain("conic-gradient");
  });
});
