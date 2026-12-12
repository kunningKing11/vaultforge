import { Text } from "@coinbase/cds-web/typography";

import { assetIconPath, chainIconPath } from "../assetIcons";
import { cryptoDisplaySymbol, formatWei } from "../format";
import type { Asset, Network, NetworkId } from "../types";
import { CdsSelect } from "./CdsSelect";
import { assetKey } from "./model";
import { PortfolioAmount } from "./PortfolioPrivacy";

export function nativeMaxReserveNote(network: NetworkId): string {
  const extra =
    network === "solana" ? " and account rent" : network === "xrpl" ? " and account reserve" : "";
  return `Max reserves the estimated network fee${extra}.`;
}

export async function resolveMaxAmount({
  asset,
  resolveNativeMax,
}: {
  asset: Asset;
  resolveNativeMax: () => Promise<string | null>;
}): Promise<string | null> {
  if (asset.token_address) {
    if (!/^\d+$/.test(asset.balance) || BigInt(asset.balance) <= 0n) {
      throw new Error("No balance is available.");
    }
    return formatWei(asset.balance, asset.decimals, asset.decimals);
  }
  const baseUnits = await resolveNativeMax();
  if (baseUnits === null) return null;
  if (!/^\d+$/.test(baseUnits) || BigInt(baseUnits) <= 0n) {
    throw new Error("Insufficient native balance after reserving the network fee.");
  }
  return formatWei(baseUnits, asset.decimals, asset.decimals);
}

export function NetworkSelect({
  disabled = false,
  label,
  networks,
  onChange,
  value,
}: {
  disabled?: boolean;
  label: string;
  networks: readonly Network[];
  onChange: (networkId: NetworkId) => void;
  value: NetworkId | "";
}) {
  return (
    <CdsSelect
      disabled={disabled || networks.length === 0}
      label={label}
      onChange={(next) => {
        const network = networks.find((candidate) => candidate.id === next);
        if (network) onChange(network.id);
      }}
      options={networks.map((network) => ({
        icon: chainIconPath(network.id),
        label: network.name,
        value: network.id,
      }))}
      searchable
      style={{ width: "100%" }}
      value={value}
    />
  );
}

export function assetSelectOptions(assets: readonly Asset[], useCryptoSymbols: boolean) {
  const labels = assets.map(
    (asset) =>
      `${cryptoDisplaySymbol(asset.symbol, asset.unicode_symbol, useCryptoSymbols)} - ${asset.name}`,
  );
  return assets.map((asset, index) => ({
    icon: assetIconPath(asset),
    label:
      labels.indexOf(labels[index]) === labels.lastIndexOf(labels[index])
        ? labels[index]
        : `${labels[index]} (${asset.token_address ?? "native"})`,
    value: assetKey(asset),
  }));
}

export function AssetSelect({
  assets,
  disabled = false,
  label,
  onChange,
  useCryptoSymbols,
  value,
}: {
  assets: readonly Asset[];
  disabled?: boolean;
  label: string;
  onChange: (asset: Asset) => void;
  useCryptoSymbols: boolean;
  value: string;
}) {
  return (
    <CdsSelect
      disabled={disabled || assets.length === 0}
      label={label}
      onChange={(next) => {
        const asset = assets.find((candidate) => assetKey(candidate) === next);
        if (asset) onChange(asset);
      }}
      options={assetSelectOptions(assets, useCryptoSymbols)}
      searchable
      style={{ width: "100%" }}
      value={value}
    />
  );
}

export function AssetBalanceNote({
  asset,
  useCryptoSymbols,
}: {
  asset: Asset | undefined;
  useCryptoSymbols: boolean;
}) {
  if (!asset) return null;
  const symbol = cryptoDisplaySymbol(asset.symbol, asset.unicode_symbol, useCryptoSymbols);
  return (
    <Text color="fgMuted" font="caption" textTransform="none">
      Cached balance: <PortfolioAmount>{formatWei(asset.balance, asset.decimals)}</PortfolioAmount>{" "}
      {symbol}. Live funds are checked before signing.
    </Text>
  );
}

export function NativeMaxReserveNote({ asset }: { asset: Asset | undefined }) {
  if (!asset || asset.token_address) return null;
  return (
    <Text color="fgMuted" font="caption" textTransform="none">
      {nativeMaxReserveNote(asset.network)}
    </Text>
  );
}
