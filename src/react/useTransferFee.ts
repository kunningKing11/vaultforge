import { useEffect, useState } from "react";

import type { NetworkId, TransferFeePreview } from "../types";
import { walletApi } from "../walletApi";

const FEE_ESTIMATE_DEBOUNCE_MS = 500;

/** Loads the backend fee estimate for the current send draft. */
export function useTransferFeeEstimate({
  amount,
  network,
  tokenAddress,
  to,
}: {
  amount: string;
  network: NetworkId;
  tokenAddress: string | null;
  to: string;
}): { loading: boolean; preview: TransferFeePreview | null } {
  const [result, setResult] = useState<{ key: string; preview: TransferFeePreview } | null>(null);
  const [loading, setLoading] = useState(false);
  const ready = amount !== "" && amount !== "0" && to.trim() !== "" && network !== "bitcoin";
  const key = JSON.stringify([amount, network, tokenAddress, to.trim()]);

  useEffect(() => {
    if (!ready) {
      setResult(null);
      setLoading(false);
      return;
    }
    let cancelled = false;
    const timer = setTimeout(() => {
      setLoading(true);
      void walletApi
        .previewTransferFee({ amount, network, tokenAddress, to: to.trim() })
        .then((preview) => {
          if (!cancelled) setResult({ key, preview });
        })
        .catch(() => {
          if (!cancelled) setResult(null);
        })
        .finally(() => {
          if (!cancelled) setLoading(false);
        });
    }, FEE_ESTIMATE_DEBOUNCE_MS);
    return () => {
      cancelled = true;
      clearTimeout(timer);
    };
  }, [amount, key, network, ready, tokenAddress, to]);

  return { loading, preview: ready && result?.key === key ? result.preview : null };
}
