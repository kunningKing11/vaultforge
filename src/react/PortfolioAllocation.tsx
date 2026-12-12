import { ContentCard } from "@coinbase/cds-web/cards/ContentCard";
import { Box, HStack, VStack } from "@coinbase/cds-web/layout";
import { Text } from "@coinbase/cds-web/typography";
import { DefaultLegendEntry } from "@coinbase/cds-web/visualizations/chart";
import { useEffect, useState } from "react";

import { assetIconPath, averageIconColor, UNKNOWN_ASSET_ICON } from "../assetIcons";
import { cryptoDisplaySymbol, money, usdToFiat } from "../format";
import { networkDisplayName } from "../networks";
import type { FiatCurrency } from "../types";
import type { AssetGroup } from "./assetGroups";
import { PortfolioAmount, usePortfolioPrivacy } from "./PortfolioPrivacy";

const sliceColors = [
  "var(--color-accentBoldBlue)",
  "var(--color-accentBoldPurple)",
  "var(--color-accentBoldGreen)",
  "var(--color-accentBoldYellow)",
  "var(--color-accentBoldRed)",
  "var(--color-accentBoldGray)",
];
const minimumSlices = 5;
const significantShare = 0.02;
const percentage = new Intl.NumberFormat(undefined, { style: "percent", maximumFractionDigits: 1 });

function useAverageIconColors(iconKey: string): Record<string, string> {
  const [colors, setColors] = useState<Record<string, string>>({});
  useEffect(() => {
    if (!iconKey) return;
    let cancelled = false;
    for (const icon of iconKey.split("\n")) {
      void averageIconColor(icon).then((color) => {
        if (cancelled || !color) return;
        setColors((current) => (current[icon] === color ? current : { ...current, [icon]: color }));
      });
    }
    return () => {
      cancelled = true;
    };
  }, [iconKey]);
  return colors;
}

export function PortfolioAllocation({
  groups,
  fiatCurrency,
  usdExchangeRate,
  useCryptoSymbols,
}: {
  groups: AssetGroup[];
  fiatCurrency: FiatCurrency;
  usdExchangeRate: number;
  useCryptoSymbols: boolean;
}) {
  const { hidden } = usePortfolioPrivacy();
  const priced = groups.filter(({ valueUsd }) => Number.isFinite(valueUsd) && valueUsd > 0);
  const total = priced.reduce((sum, { valueUsd }) => sum + valueUsd, 0);
  const significantCount = priced.filter(
    ({ valueUsd }) => valueUsd / total >= significantShare,
  ).length;
  const individualCount = Math.min(priced.length, Math.max(minimumSlices, significantCount));
  const slices = priced.slice(0, individualCount).map(({ id, asset, members, valueUsd }) => {
    const symbol = cryptoDisplaySymbol(asset.symbol, asset.unicode_symbol, useCryptoSymbols);
    const icon = assetIconPath(asset);
    return {
      id,
      name: members.length === 1 ? `${symbol} · ${networkDisplayName(asset.network)}` : symbol,
      valueUsd,
      icon: icon === UNKNOWN_ASSET_ICON ? null : icon,
    };
  });
  const remaining = priced.slice(individualCount);
  if (remaining.length) {
    slices.push({
      id: "other",
      name: `Other (${remaining.length})`,
      valueUsd: remaining.reduce((sum, { valueUsd }) => sum + valueUsd, 0),
      icon: null,
    });
  }
  const iconColors = useAverageIconColors(
    [...new Set(slices.flatMap(({ icon }) => (icon ? [icon] : [])))].join("\n"),
  );
  const colorFor = (icon: string | null, index: number) =>
    (icon ? iconColors[icon] : undefined) ?? sliceColors[index % sliceColors.length];

  let start = 0;
  const stops = slices.map(({ valueUsd, icon }, index) => {
    const end = index === slices.length - 1 ? 100 : start + (valueUsd / total) * 100;
    const stop = `${colorFor(icon, index)} ${start}% ${end}%`;
    start = end;
    return stop;
  });

  return (
    <ContentCard background="bgElevation1" borderRadius={400} gap={2} padding={3}>
      <Text as="h2" font="title2">
        Portfolio allocation
      </Text>
      {total > 0 && Number.isFinite(total) ? (
        <HStack alignItems="center" flexWrap="wrap" gap={3}>
          <Box
            aria-hidden="true"
            background="bgTertiary"
            borderRadius={1000}
            flexShrink={0}
            height="176px"
            style={hidden ? undefined : { backgroundImage: `conic-gradient(${stops.join(", ")})` }}
            width="176px"
          />
          <VStack aria-label="Portfolio allocation by asset" flexGrow={1} gap={1} role="list">
            {slices.map(({ id, name, valueUsd, icon }, index) => (
              <HStack
                alignItems="center"
                gap={2}
                justifyContent="space-between"
                key={id}
                role="listitem"
              >
                <DefaultLegendEntry color={colorFor(icon, index)} label={name} seriesId={id} />
                <HStack alignItems="center" gap={1}>
                  <Text color="fgMuted" font="label2">
                    <PortfolioAmount>
                      {money(usdToFiat(valueUsd, usdExchangeRate), fiatCurrency)}
                    </PortfolioAmount>
                  </Text>
                  <Text font="label2">
                    <PortfolioAmount>{percentage.format(valueUsd / total)}</PortfolioAmount>
                  </Text>
                </HStack>
              </HStack>
            ))}
          </VStack>
        </HStack>
      ) : (
        <Text color="fgMuted" font="body">
          No priced assets to chart.
        </Text>
      )}
    </ContentCard>
  );
}
