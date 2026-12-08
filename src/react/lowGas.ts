import { toWei } from "../format";
import { networkById } from "../networks";
import type { Asset, NetworkId } from "../types";

// Advisory headroom for routine transfers, in native units. Calibrated against mainnet fees
// on 2026-12-08, including Solana token-account rent and XRP Ledger account reserves.
const lowGasThresholds: Partial<Record<NetworkId, string>> = {
  arbitrum_one: "0.00003",
  avalanche_c: "0.01",
  base: "0.00003",
  bitcoin: "0.00002",
  bnb: "0.00005",
  ethereum: "0.0003",
  monad: "0.1",
  optimism: "0.00001",
  polygon: "0.05",
  solana: "0.005",
  tron: "20",
  xrpl: "2",
};

export function lowGasWarnings(assets: readonly Asset[]): ReadonlyMap<NetworkId, string> {
  const warnings = new Map<NetworkId, string>();
  for (const asset of assets) {
    if (asset.token_address != null) continue;
    const threshold = lowGasThresholds[asset.network];
    const network = networkById(asset.network);
    if (!threshold || !network) continue;
    const balance = BigInt(asset.balance);
    if (balance > 0n && balance < BigInt(toWei(threshold, network.nativeAsset.decimals))) {
      warnings.set(
        network.id,
        network.id === "xrpl"
          ? "Low XRP balance on XRP Ledger. Account reserves may limit how much you can send."
          : `Low ${network.nativeAsset.symbol} balance for network fees on ${network.name}.`,
      );
    }
  }
  return warnings;
}
