import { Switch } from "@coinbase/cds-web/controls";
import { HStack, VStack } from "@coinbase/cds-web/layout";
import { Text } from "@coinbase/cds-web/typography";
import { useEffect, useRef, useState } from "react";

import { formatError, formatWei } from "../format";

export type UtxoOption = {
  count: number;
  feeSats: string;
  changeSats: string;
};

export type UtxoPreview = {
  feeRateSatVb: number;
  totalUtxos: number;
  minimumUtxos: number;
  autoUtxos: number;
  options: readonly UtxoOption[];
};

export type UtxoPreviewState<T extends UtxoPreview> = {
  error: string | null;
  loading: boolean;
  preview: T | null;
};

/** Loads a fee-aware UTXO preview for the entered amount. */
export function useUtxoPreview<T extends UtxoPreview>(
  amount: string | null,
  load: (amount: string) => Promise<T>,
): UtxoPreviewState<T> {
  const [preview, setPreview] = useState<T | null>(null);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const loadRef = useRef(load);
  loadRef.current = load;

  useEffect(() => {
    if (!amount) {
      setPreview(null);
      setLoading(false);
      setError(null);
      return;
    }
    let cancelled = false;
    const timer = setTimeout(() => {
      setLoading(true);
      setError(null);
      void loadRef
        .current(amount)
        .then((result) => {
          if (!cancelled) setPreview(result);
        })
        .catch((cause) => {
          if (!cancelled) {
            setPreview(null);
            setError(formatError(cause));
          }
        })
        .finally(() => {
          if (!cancelled) setLoading(false);
        });
    }, 400);
    return () => {
      cancelled = true;
      clearTimeout(timer);
    };
  }, [amount]);

  return { error, loading, preview };
}

/**
 * Fee-aware UTXO count picker shared by Bitcoin and Zcash.
 * `preview` is null while the amount is empty or a request is pending.
 */
export function UtxoPicker({
  auto,
  count,
  error,
  feeDecimals,
  feeFiat,
  feeSymbol,
  loading,
  onChange,
  preview,
  title = "Spendable coins",
}: {
  auto: boolean;
  count: number | null;
  error: string | null;
  feeDecimals: number;
  feeFiat?: (fee: string) => string;
  feeSymbol: string;
  loading: boolean;
  onChange: (auto: boolean, count: number | null) => void;
  preview: UtxoPreview | null;
  title?: string;
}) {
  const onChangeRef = useRef(onChange);
  onChangeRef.current = onChange;

  const total = preview?.totalUtxos ?? 0;
  const minimum = preview?.minimumUtxos ?? 0;
  const selected = preview
    ? auto
      ? preview.autoUtxos
      : Math.min(Math.max(count ?? preview.autoUtxos, minimum), total)
    : 0;

  useEffect(() => {
    if (!preview || preview.totalUtxos === 0 || auto) return;
    const value = count ?? preview.autoUtxos;
    if (value < preview.minimumUtxos || value > preview.totalUtxos) {
      onChangeRef.current(false, preview.autoUtxos);
    }
  }, [preview, auto, count]);

  const option = preview?.options.find((candidate) => candidate.count === selected);
  const optionFiat = option && feeFiat ? feeFiat(option.feeSats) : "";

  return (
    <VStack gap={2}>
      <HStack alignItems="flex-start" justifyContent="space-between">
        <VStack gap={0.5}>
          <Text font="label1">{title}</Text>
          <Text color="fgMuted" font="body">
            {preview
              ? `${selected} of ${total} spendable · ${preview.feeRateSatVb} sat/vB`
              : loading
                ? "Estimating coins and fee rate…"
                : "Enter an amount to estimate coin selection."}
          </Text>
        </VStack>
        <Switch
          checked={auto}
          disabled={!preview || total === 0}
          onChange={(event) => {
            const nextAuto = event.target.checked;
            onChange(nextAuto, nextAuto ? null : (preview?.autoUtxos ?? null));
          }}
        >
          Auto
        </Switch>
      </HStack>
      {error && (
        <Text color="fgWarning" font="body">
          {error}
        </Text>
      )}
      {preview && total > 0 && minimum > 0 && (
        <>
          <input
            aria-label="Number of coins to spend"
            className="utxo-slider"
            disabled={auto}
            max={total}
            min={minimum}
            onChange={(event) => onChange(false, Number(event.target.value))}
            step={1}
            type="range"
            value={selected}
          />
          <div aria-hidden="true" className="utxo-slider-ticks">
            {Array.from({ length: total - minimum + 1 }, (_, index) => (
              <span className="utxo-slider-tick" key={index} />
            ))}
          </div>
          <HStack justifyContent="space-between">
            <Text color="fgMuted" font="caption" textTransform="none">
              {minimum}
            </Text>
            <Text color="fgMuted" font="caption" textTransform="none">
              {total}
            </Text>
          </HStack>
          {option && (
            <HStack flexWrap="wrap" gap={2}>
              <Text color="fgMuted" font="body">
                Network fee: {formatWei(option.feeSats, feeDecimals, feeDecimals)} {feeSymbol}
                {optionFiat && optionFiat !== "Price unavailable" ? ` · ${optionFiat}` : ""}
              </Text>
              <Text color="fgMuted" font="body">
                Change: {formatWei(option.changeSats, feeDecimals, feeDecimals)} {feeSymbol}
              </Text>
            </HStack>
          )}
          <Text color="fgMuted" font="caption" textTransform="none">
            {auto
              ? "Auto uses more inputs while consolidation is cheap and trims to the minimum when fees rise. Toggle Auto off to choose a count."
              : "Higher counts consolidate more coins now and usually cost a higher fee."}
          </Text>
        </>
      )}
      {preview && total > 0 && minimum === 0 && !error && (
        <Text color="fgMuted" font="body">
          Insufficient confirmed balance for this amount plus fee.
        </Text>
      )}
    </VStack>
  );
}
