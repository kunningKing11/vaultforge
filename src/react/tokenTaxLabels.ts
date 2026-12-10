import { formatWei } from "../format";
import type { Asset } from "../types";

type TransferTax = {
  basisPoints: number;
  maximumFee?: string | null;
};

function taxForAsset(asset: Asset): TransferTax | undefined {
  if (asset.transfer_tax && asset.transfer_tax.basisPoints > 0) {
    return asset.transfer_tax;
  }
  const schedule = asset.solana_token?.fee_schedule;
  if (schedule && schedule.basisPoints > 0) {
    return { basisPoints: schedule.basisPoints, maximumFee: schedule.maximumFee };
  }
  return undefined;
}

function estimatedTaxFee(amountBaseUnits: string, tax: TransferTax): string | null {
  try {
    let fee = (BigInt(amountBaseUnits) * BigInt(tax.basisPoints)) / 10_000n;
    if (tax.maximumFee) {
      const maximumFee = BigInt(tax.maximumFee);
      if (fee > maximumFee) fee = maximumFee;
    }
    return fee.toString();
  } catch {
    return null;
  }
}

/**
 * Tooltip copy from chain tax metadata fetched with the asset.
 * Amount-specific fee is an estimate from the stored rate/cap; signing paths
 * revalidate the actual fee before broadcast.
 */
export function transferTaxLabels(
  asset: Asset | undefined,
  amountBaseUnits: string | null,
  symbol = asset?.symbol ?? "",
  side?: "Input" | "Output",
): string[] {
  if (!asset) return [];
  const tax = taxForAsset(asset);
  if (!tax) return [];

  const percent = tax.basisPoints / 100;
  const heading = side ? `${side} token transfer tax` : "Token transfer tax";
  const cap = tax.maximumFee
    ? `, capped at ${formatWei(tax.maximumFee, asset.decimals, asset.decimals)} ${symbol} per transfer`
    : "";
  const fee = amountBaseUnits ? estimatedTaxFee(amountBaseUnits, tax) : null;
  if (fee !== null && BigInt(fee) > 0n) {
    return [
      `${heading}: this transfer carries an estimated ${percent}% token tax — about ${formatWei(fee, asset.decimals, asset.decimals)} ${symbol} on this amount${cap}. The recipient receives the amount after this tax.`,
    ];
  }
  return [
    `${heading}: this token charges ${percent}% transfer tax${cap}. Amounts received are reduced by this tax.`,
  ];
}

export function transferTaxLabelsForAssets(
  entries: {
    asset: Asset | undefined;
    amountBaseUnits: string | null;
    symbol?: string;
    side?: "Input" | "Output";
  }[],
): string[] {
  return entries.flatMap((entry) =>
    transferTaxLabels(entry.asset, entry.amountBaseUnits, entry.symbol, entry.side),
  );
}
