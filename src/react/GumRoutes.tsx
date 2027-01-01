import { Button } from "@coinbase/cds-web/buttons";
import { VStack } from "@coinbase/cds-web/layout";
import { Text } from "@coinbase/cds-web/typography";
import { useEffect, useRef, useState } from "react";

import { formatError, formatWei, money, shortCrypto, usdToFiat } from "../format";
import { networkById } from "../networks";
import type { Asset, FiatCurrency, WalletSession } from "../types";
import { type GumOrder, type GumRoute, type GumStep, walletApi } from "../walletApi";
import type { CctpRunner } from "./BridgeView";
import { slippageBasisPoints } from "./slippage";
import { swapFiatValue } from "./SwapFiatValue";

const mainnets = new Map([
  ["bitcoin", "bitcoin:mainnet"],
  ["solana", "solana:mainnet"],
  ["tron", "tron:mainnet"],
]);

export function gumEndpoint(asset: Pick<Asset, "network" | "token_address">) {
  const network = networkById(asset.network);
  const chain = network?.kind === "evm" ? "evm:" + network.chainId : mainnets.get(asset.network);
  return chain ? { chain, token: asset.token_address ?? "native" } : null;
}

export type GumExecution = {
  run: CctpRunner;
  onSession: (session: WalletSession) => void;
  track: (id: string) => void;
};

/** Fiat value first, when the asset has a price, then the crypto amount. */
export function gumAmountText(
  baseUnits: string,
  asset: Asset,
  currency: FiatCurrency,
  rate: number,
) {
  const crypto = shortCrypto(baseUnits, asset.decimals) + " " + asset.symbol;
  const fiat = swapFiatValue(baseUnits, asset, currency, rate);
  return fiat.startsWith("≈") ? fiat + " · " + crypto : crypto;
}

const outcomes: Record<string, string> = {
  awaiting_signature: "Waiting for the next step",
  delivered: "Delivered",
  dropped: "Transaction not seen yet. It may still arrive",
  executing: "In progress",
  expired: "Expired",
  failed: "Failed",
  refunded: "Refunded",
  refunding: "Refund in progress",
};

export function gumStatusText(
  result: Pick<
    GumOrder,
    | "status"
    | "verified"
    | "verification"
    | "detail"
    | "refunded"
    | "sourceTx"
    | "destinationTx"
    | "refundTx"
  >,
) {
  const outcome = outcomes[result.status] ?? result.status;
  const { refunded } = result;
  return [
    result.verified ? outcome + ", verified on chain" : outcome + ", reported by GUM",
    refunded &&
      "Returned " +
        formatWei(refunded.amount, refunded.decimals, refunded.decimals) +
        (refunded.symbol ? " " + refunded.symbol : ""),
    result.verification,
    result.detail,
    result.sourceTx && "Sent " + result.sourceTx,
    result.destinationTx && "Received " + result.destinationTx,
    result.refundTx && "Refund " + result.refundTx,
  ]
    .filter(Boolean)
    .join(" · ");
}

export function gumStepText(step: GumStep) {
  const label = step.label || step.kind;
  if (step.spender) {
    return label + " · Spender " + step.spender;
  }
  return step.to ? label + " · To " + step.to : label;
}

export function GumTracking({
  disabled,
  execution,
  id,
}: {
  disabled: boolean;
  execution: GumExecution;
  id: string;
}) {
  const [status, setStatus] = useState("Checking GUM order…");
  const [resumable, setResumable] = useState(false);
  const [round, setRound] = useState(0);
  const gate = useRef(false);
  useEffect(() => {
    let active = true;
    let timer: ReturnType<typeof setTimeout>;
    async function poll() {
      let delay = 3000;
      try {
        const result = await walletApi.gumStatus(id);
        if (!active) return;
        setStatus(gumStatusText(result));
        setResumable(Boolean(result.resumable));
        if (result.verified) return;
        if (["delivered", "refunded", "expired", "failed"].includes(result.status)) delay = 30000;
      } catch (error) {
        if (!active) return;
        const retry = /Retry after (\d+)/.exec(String(error));
        delay = Math.max(3000, Number(retry?.[1] ?? 5) * 1000);
        setStatus("GUM status unavailable. Retrying…");
      }
      timer = setTimeout(poll, delay);
    }
    void poll();
    return () => {
      active = false;
      clearTimeout(timer);
    };
  }, [id, round]);
  async function resume() {
    if (gate.current) return;
    gate.current = true;
    setResumable(false);
    try {
      const session = await execution.run(() => walletApi.gumExecute(id));
      if (session) execution.onSession(session);
    } finally {
      gate.current = false;
      setRound((current) => current + 1);
    }
  }
  return (
    <VStack gap={1}>
      <Text role="status" font="body" textTransform="none" style={{ overflowWrap: "anywhere" }}>
        {status} · Order {id}
      </Text>
      {resumable && (
        <Button variant="secondary" disabled={disabled} onClick={resume}>
          Continue signing
        </Button>
      )}
    </VStack>
  );
}

export function GumRoutes({
  execution,
  from,
  to,
  amount,
  slippage,
  disabled,
  currency,
  rate,
}: {
  execution?: GumExecution;
  from: Asset;
  to: Asset;
  amount: string;
  slippage: string;
  disabled: boolean;
  currency: FiatCurrency;
  rate: number;
}) {
  const received = (baseUnits: string) => gumAmountText(baseUnits, to, currency, rate);
  const fiat = (usd: string | number) => money(usdToFiat(Number(usd), rate), currency);
  const input = gumEndpoint(from);
  const output = gumEndpoint(to);
  const [routes, setRoutes] = useState<GumRoute[]>([]);
  const [error, setError] = useState("");
  const [loading, setLoading] = useState(false);
  const [order, setOrder] = useState<GumOrder>();
  const gate = useRef(false);
  useEffect(() => {
    if (!routes.length) return;
    const timer = setTimeout(
      () => setRoutes([]),
      Math.min(...routes.map((item) => item.expiresAt)) - Date.now(),
    );
    return () => clearTimeout(timer);
  }, [routes]);
  useEffect(() => {
    if (!order) return;
    const timer = setTimeout(
      () => {
        setOrder(undefined);
        setError("Order expired. Compare routes again.");
      },
      order.expiresAt - Date.now() - 5000,
    );
    return () => clearTimeout(timer);
  }, [order]);
  if (!input || !output) {
    const unsupported = !input ? from : to;
    return (
      <Text font="caption" color="fgMuted" textTransform="none">
        GUM routing is unavailable on{" "}
        {networkById(unsupported.network)?.name ?? unsupported.network}.
      </Text>
    );
  }
  async function review(id: string) {
    if (gate.current) return;
    gate.current = true;
    setLoading(true);
    setError("");
    try {
      const selected = await walletApi.gumOrder(id);
      setOrder(selected);
      setRoutes([]);
    } catch (error) {
      setError(formatError(error));
    } finally {
      gate.current = false;
      setLoading(false);
    }
  }
  async function execute(selected: GumOrder) {
    if (!execution || gate.current) return;
    gate.current = true;
    setLoading(true);
    setOrder(undefined);
    try {
      const session = await execution.run(async () => {
        try {
          return await walletApi.gumExecute(selected.id);
        } finally {
          execution.track(selected.id);
        }
      });
      if (session) execution.onSession(session);
    } finally {
      gate.current = false;
      setLoading(false);
    }
  }
  if (order) {
    const fee = order.networkFee;
    const steps = order.steps ?? [];
    const manual = steps[0]?.kind === "manual";
    return (
      <VStack
        gap={2}
        background="bgSecondary"
        borderRadius={300}
        padding={3}
        style={{ overflowWrap: "anywhere" }}
      >
        <Text font="headline" textTransform="none">
          Review GUM swap · {order.route.name}
        </Text>
        <Text font="body">
          Slippage {order.quotedSlippageBps} bps
          {order.quotedFeeUsd != null && " · Quoted route fee " + fiat(order.quotedFeeUsd)}
        </Text>
        <Text font="body">
          Send {formatWei(order.amountIn, from.decimals, from.decimals)} {from.symbol} on{" "}
          {networkById(from.network)?.name}
        </Text>
        <Text font="body">
          Receive {received(order.amountOut)} on {networkById(to.network)?.name}
        </Text>
        <Text font="body">Minimum {received(order.minAmountOut)}</Text>
        <Text font="body">
          Maximum network fee {formatWei(fee.feeAmount, fee.decimals, fee.decimals)} {fee.feeSymbol}
        </Text>
        <Text font="caption" textTransform="none">
          Recipient {order.recipient}
        </Text>
        {order.routeFee && (
          <Text font="body" textTransform="none">
            Route fee{" "}
            {formatWei(order.routeFee.amount, order.routeFee.decimals, order.routeFee.decimals)}{" "}
            {order.routeFee.symbol}
          </Text>
        )}
        {order.deposit && (
          <Text font="caption" textTransform="none">
            Router deposit {order.deposit.address}
          </Text>
        )}
        {!manual &&
          steps.map((step, index) => (
            <Text key={index} font="caption" textTransform="none">
              Step {index + 1} of {steps.length} · {gumStepText(step)}
            </Text>
          ))}
        <Text font="caption" textTransform="none">
          Refund to {order.sender}
        </Text>
        {!manual && !order.deposit && from.network !== to.network && (
          <Text font="caption" textTransform="none" color="fgMuted">
            The wallet checked what leaves this account. The router decides delivery on the other
            network, so the wallet verifies it after arrival.
          </Text>
        )}
        {steps.length > 1 && steps[0]?.kind === "svm" && (
          <Text font="caption" textTransform="none" color="fgMuted">
            These transactions run one after another. If a later one fails, you may hold a token
            from the middle of the route.
          </Text>
        )}
        {order.deferred && (
          <Text font="caption" textTransform="none" color="fgMuted">
            The wallet checks later steps after the approval confirms. If one fails, the approval
            for this amount stays in place.
          </Text>
        )}
        <Text font="caption" textTransform="none">
          {manual ? "Deposit" : "Sign"} before {new Date(order.expiresAt).toLocaleString()}.
        </Text>
        <Button
          disabled={disabled || loading || Date.now() >= order.expiresAt}
          onClick={() => execute(order)}
        >
          Confirm, sign and send
        </Button>
        <Button variant="secondary" disabled={loading} onClick={() => setOrder(undefined)}>
          Cancel
        </Button>
      </VStack>
    );
  }
  async function compare() {
    if (!input || !output || gate.current) return;
    gate.current = true;
    setLoading(true);
    setRoutes([]);
    setError("");
    try {
      const results = await walletApi.gumRoutes(
        from.network,
        to.network,
        input,
        output,
        amount,
        slippageBasisPoints(slippage),
      );
      const available = results.filter(
        (item) =>
          item.expiresAt > Date.now() &&
          item.route?.name &&
          /^\d+$/.test(item.amountOut) &&
          /^\d+$/.test(item.minAmountOut),
      );
      setRoutes(available);
      if (!available.length) setError("No GUM routes available for this pair and slippage.");
    } catch (failure) {
      setError(formatError(failure));
    } finally {
      gate.current = false;
      setLoading(false);
    }
  }
  return (
    <VStack gap={2}>
      <Button
        block
        variant="secondary"
        disabled={disabled || loading || !amount || amount === "0"}
        onClick={compare}
      >
        {loading ? "Comparing GUM routes…" : "Compare GUM routes (beta)"}
      </Button>
      {error && (
        <Text role="alert" font="body" color="fgNegative">
          {error}
        </Text>
      )}
      {routes.length > 0 && (
        <VStack gap={2} role="group" aria-label="GUM route estimates">
          <Text font="headline">GUM routes</Text>
          {routes.map(
            (
              {
                depositMode,
                id,
                route,
                amountOut,
                minAmountOut,
                slippageBps,
                sourceGasUsd,
                etaSeconds,
                warning,
              },
              index,
            ) => (
              <VStack
                key={route.id + index}
                gap={1}
                background="bgSecondary"
                borderRadius={300}
                padding={3}
              >
                <Text font="headline" textTransform="none">
                  {route.name} · {received(amountOut)}
                </Text>
                <Text font="caption" color="fgMuted" textTransform="none">
                  Minimum {received(minAmountOut)} · {slippageBps} bps
                  {sourceGasUsd != null && " · Gas " + fiat(sourceGasUsd)}
                  {etaSeconds != null && " · " + etaSeconds + "s"}
                </Text>
                {warning === "loses-value" && (
                  <Text font="caption" textTransform="none" color="fgNegative">
                    This route returns much less than you send.
                  </Text>
                )}
                {id && execution ? (
                  <Button disabled={disabled || loading} onClick={() => review(id)}>
                    {depositMode ? "Review deposit" : "Review swap"}
                  </Button>
                ) : (
                  <Text font="caption" textTransform="none" color="fgMuted">
                    Estimate only
                  </Text>
                )}
              </VStack>
            ),
          )}
        </VStack>
      )}
    </VStack>
  );
}
