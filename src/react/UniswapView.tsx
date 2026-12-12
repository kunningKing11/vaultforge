import { Button } from "@coinbase/cds-web/buttons";
import { ContentCard } from "@coinbase/cds-web/cards/ContentCard";
import { Icon } from "@coinbase/cds-web/icons/Icon";
import { HStack, VStack } from "@coinbase/cds-web/layout";
import { Text } from "@coinbase/cds-web/typography";
import { useEffect, useRef, useState } from "react";

import { assetIconPath, chainIconPath } from "../assetIcons";
import { cryptoDisplaySymbol, formatError, formatWei, toWei } from "../format";
import { networkById } from "../networks";
import type {
  Asset,
  CctpComposition,
  CctpSwapQuote,
  FiatCurrency,
  NetworkId,
  UniswapOperation,
  UniswapQuote,
} from "../types";
import { AmountMaxField } from "./AmountMaxField";
import { AnimatedNumber } from "./AnimatedNumber";
import { CdsSelect } from "./CdsSelect";
import { ExplorerLink } from "./ExplorerLink";
import { assetKey, sortAssetsForSelection, sortNetworksForSelection } from "./model";
import { PortfolioAmount } from "./PortfolioPrivacy";
import { ShortcutButton } from "./shortcuts";
import { slippageBasisPoints } from "./slippage";
import { SlippagePicker } from "./SlippagePicker";
import { SwapFiatValue } from "./SwapFiatValue";
import { SwapPlatformFee } from "./SwapPlatformFee";
import { SwapRoutePreview } from "./SwapRoutePreview";
import { SwapStepper } from "./SwapStepper";
import { SwapTokenFees } from "./SwapTokenFees";
import { transferTaxLabelsForAssets } from "./tokenTaxLabels";
import { TokenTaxWarning } from "./TokenTaxWarning";
import { nativeSwapToken, quoteProvider } from "./uniswapFlow";
import type { UniswapController } from "./useUniswap";

const QUOTE_REFRESH_SECONDS = 15;

function maximumNetworkFee(trade: UniswapQuote, fallbackSymbol = ""): string {
  const native = networkById(trade.network)?.nativeAsset;
  const decimals = native?.decimals ?? 18;
  return `${formatWei(trade.approval_max_fee ?? trade.swap_max_fee ?? "0", decimals, decimals)} ${native?.symbol ?? fallbackSymbol}`;
}

export function UniswapView({
  assets,
  busy,
  controller,
  enabledNetworks,
  useCryptoSymbols = false,
  fiatCurrency = "USD",
  usdExchangeRate = 1,
  onSelectCctp,
  onSelectComposition,
  onSettled,
  preset,
  suspended = false,
}: {
  assets: Asset[];
  fiatCurrency?: FiatCurrency;
  usdExchangeRate?: number;
  enabledNetworks?: NetworkId[];
  useCryptoSymbols?: boolean;
  busy: boolean;
  controller: UniswapController;
  onSelectCctp?: (quote: CctpSwapQuote) => void;
  onSelectComposition?: (route: CctpComposition) => void;
  onSettled?: (operation: UniswapOperation) => void;
  preset?: CctpComposition;
  suspended?: boolean;
}) {
  const [selectedNetwork, setSelectedNetwork] = useState(preset?.swap_network ?? "");
  const [destinationChoice, setDestinationChoice] = useState(preset?.swap_network ?? "");
  const [input, setInput] = useState(
    preset ? swapTokenKey(preset.swap_network, preset.token_in) : "",
  );
  const [output, setOutput] = useState(
    preset ? swapTokenKey(preset.swap_network, preset.token_out) : "",
  );
  const [formAmount, setAmount] = useState("");
  const [slippage, setSlippage] = useState(preset ? "Custom" : "0.5");
  const [customSlippage, setCustomSlippage] = useState(
    preset ? String(preset.slippage_bps / 100) : "",
  );
  const [startedQuoteId, setStartedQuoteId] = useState<string | null>(null);
  const [formError, setFormError] = useState<string | null>(null);
  const [preferCctp, setPreferCctp] = useState<boolean | null>(null);
  const [refreshCountdown, setRefreshCountdown] = useState(QUOTE_REFRESH_SECONDS);
  const networks = sortNetworksForSelection(
    (enabledNetworks ?? controller.data.networks).filter(
      (id) => !enabledNetworks || enabledNetworks.includes(id),
    ),
    assets,
  );
  const network =
    networks.find((candidate) => candidate.id === selectedNetwork)?.id ??
    (preset ? undefined : networks[0]?.id);
  const tokens = sortAssetsForSelection(assets.filter((asset) => asset.network === network));
  const from = input ? tokens.find((asset) => assetKey(asset) === input) : tokens[0];
  const destination =
    networks.find((candidate) => candidate.id === destinationChoice)?.id ?? network;
  const outputs = sortAssetsForSelection(
    assets.filter(
      (asset) => asset.network === destination && assetKey(asset) !== (from ? assetKey(from) : ""),
    ),
  );
  const to = output ? outputs.find((asset) => assetKey(asset) === output) : outputs[0];
  const amount =
    preset && from ? formatWei(preset.amount_base_units, from.decimals, from.decimals) : formAmount;
  const locked = busy || Boolean(preset);
  const options = (choices: Asset[]) => {
    const labels = choices.map(
      (asset) =>
        `${cryptoDisplaySymbol(asset.symbol, asset.unicode_symbol, useCryptoSymbols)} - ${asset.name}`,
    );
    return choices.map((asset, index) => ({
      value: assetKey(asset),
      icon: assetIconPath(asset),
      label:
        labels.indexOf(labels[index]) === labels.lastIndexOf(labels[index])
          ? labels[index]
          : `${labels[index]} (${asset.token_address ?? "native"})`,
    }));
  };
  const fromKey = from ? assetKey(from) : "";
  const toKey = to ? assetKey(to) : "";
  useEffect(() => {
    if (destination && destinationChoice !== destination) setDestinationChoice(destination);
    if (network && selectedNetwork !== network) setSelectedNetwork(network);
    if (fromKey && input !== fromKey) setInput(fromKey);
    if (toKey && output !== toKey) setOutput(toKey);
  }, [destination, destinationChoice, fromKey, input, network, output, selectedNetwork, toKey]);
  const activeOperation = [...controller.data.operations]
    .reverse()
    .find((operation) => !operation.terminal);
  const active = Boolean(activeOperation);
  const [currentOperationId, setCurrentOperationId] = useState<string | null>(null);
  useEffect(() => {
    if (activeOperation) setCurrentOperationId(activeOperation.id);
    else if (!controller.data.operations.some((operation) => operation.id === currentOperationId))
      setCurrentOperationId(null);
  }, [activeOperation, controller.data.operations, currentOperationId]);
  const justCompleted = controller.data.operations.find(
    (operation) => operation.id === currentOperationId && operation.stage === "done",
  );
  const started = startedQuoteId
    ? controller.data.operations.find((operation) => operation.terms.quote_id === startedQuoteId)
    : undefined;
  const settled =
    started?.stage === "done" && started.terminal && !started.needs_sync ? started : undefined;
  const awaitingSettlement = Boolean(onSettled && started?.stage === "done" && !settled);
  const quote = controller.quote;
  const clearQuote = controller.clearQuote;
  useEffect(() => {
    clearQuote();
  }, [amount, clearQuote, customSlippage, destination, fromKey, network, slippage, toKey]);
  const change = (action: () => void) => {
    setCurrentOperationId(null);
    action();
    setFormError(null);
    setPreferCctp(null);
    controller.clearQuote();
  };
  const maximum = async () => {
    if (!from || !network) return;
    setFormError(null);
    try {
      if (from.token_address) {
        if (!/^\d+$/.test(from.balance) || BigInt(from.balance) <= 0n)
          throw new Error("No balance is available to swap.");
        change(() => setAmount(formatWei(from.balance, from.decimals, from.decimals)));
      } else {
        if (!to || !destination)
          throw new Error("Select a destination asset to calculate the network fee.");
        const next = await controller.requestQuote({
          network,
          destinationNetwork: destination,
          tokenIn: nativeSwapToken(network),
          tokenOut: to.token_address ?? nativeSwapToken(destination),
          amountBaseUnits: "0",
          slippageBps: slippageBasisPoints(slippage === "Custom" ? customSlippage : slippage),
          maxAmount: true,
        });
        if (next)
          change(() => setAmount(formatWei(next.amount_base_units, from.decimals, from.decimals)));
      }
    } catch (failure) {
      setFormError(formatError(failure));
    }
  };
  let enteredBaseUnits = "0";
  try {
    if (from && amount) enteredBaseUnits = toWei(amount, from.decimals);
  } catch {
    enteredBaseUnits = "";
  }
  const matchesBridge = (bridge: CctpSwapQuote, sourceToken: string, destinationToken: string) =>
    bridge.amount_base_units === enteredBaseUnits &&
    swapTokenKey(bridge.source, sourceToken) === fromKey &&
    swapTokenKey(bridge.destination, destinationToken) === toKey;
  const candidate = controller.cctpQuote;
  const cctpQuote =
    onSelectCctp &&
    candidate &&
    matchesBridge(candidate, candidate.source_usdc, candidate.destination_usdc)
      ? candidate
      : null;
  const composition = controller.cctpComposition;
  const composedRoute =
    onSelectComposition &&
    composition &&
    matchesBridge(
      composition.bridge,
      composition.order === "bridge_then_swap"
        ? composition.bridge.source_usdc
        : composition.token_in,
      composition.order === "bridge_then_swap"
        ? composition.token_out
        : composition.bridge.destination_usdc,
    )
      ? composition
      : null;
  const cctpOutput = cctpQuote ? BigInt(cctpQuote.amount_base_units) : null;
  const topSwapOutput = controller.quotes[0] ? BigInt(controller.quotes[0].quoted_output) : null;
  const cctpSelected =
    cctpOutput !== null &&
    (!quote || (preferCctp ?? (topSwapOutput === null || cctpOutput > topSwapOutput)));
  const nativeAsset = assets.find(
    (asset) => asset.network === network && asset.token_address == null,
  );
  const quoteOutput = quote
    ? assetForSwapToken(assets, quote.destination_network, quote.token_out)
    : undefined;
  const quoteNative = quote
    ? assets.find((asset) => asset.network === quote.network && asset.token_address == null)
    : nativeAsset;
  const getQuote = () => {
    if (!network || !destination || !from || !to) return;
    setRefreshCountdown(QUOTE_REFRESH_SECONDS);
    try {
      const amountBaseUnits = toWei(amount, from.decimals);
      if (BigInt(amountBaseUnits) === 0n) throw new Error("Enter an amount greater than zero.");
      setFormError(null);
      void controller.requestQuote({
        network,
        destinationNetwork: destination,
        tokenIn: from.token_address ?? nativeSwapToken(network),
        tokenOut: to.token_address ?? nativeSwapToken(destination),
        amountBaseUnits,
        slippageBps: slippageBasisPoints(slippage === "Custom" ? customSlippage : slippage),
      });
    } catch (failure) {
      setFormError(formatError(failure));
    }
  };
  const refresh = useRef(() => {});
  refresh.current = () => {
    if (busy || active || suspended || awaitingSettlement || settled || !amount || !from || !to)
      return;
    try {
      if (BigInt(toWei(amount, from.decimals)) === 0n) return;
      slippageBasisPoints(slippage === "Custom" ? customSlippage : slippage);
    } catch {
      return;
    }
    getQuote();
  };
  useEffect(() => {
    if (active || suspended || awaitingSettlement || settled) return;
    setRefreshCountdown(QUOTE_REFRESH_SECONDS);
    const initial = setTimeout(() => refresh.current(), 500);
    const timer = setInterval(
      () => setRefreshCountdown((current) => Math.max(0, current - 1)),
      1000,
    );
    return () => {
      clearTimeout(initial);
      clearInterval(timer);
    };
  }, [
    active,
    amount,
    awaitingSettlement,
    customSlippage,
    destination,
    fromKey,
    network,
    settled,
    slippage,
    suspended,
    toKey,
  ]);
  useEffect(() => {
    if (refreshCountdown !== 0) return;
    refresh.current();
    setRefreshCountdown(QUOTE_REFRESH_SECONDS);
  }, [refreshCountdown]);
  return (
    <VStack gap={3}>
      <ContentCard background="bgElevation1" borderRadius={400} gap={3} padding={4}>
        <Text as="h2" font="title1">
          Swap or transfer
        </Text>
        <Text color="fgMuted" font="body">
          Choose the assets and networks to swap or move between. Available swap routes and Circle
          CCTP transfers are checked live.
        </Text>
        {controller.data.networks.length === 0 && (
          <ShortcutButton
            shortcut="I"
            shortcutLabel="Load swap networks"
            variant="secondary"
            disabled={busy}
            onClick={() => void controller.load()}
          >
            Load swap networks
          </ShortcutButton>
        )}
        {controller.data.networks.length > 0 && networks.length === 0 && (
          <Text font="body">Enable networks in Settings to select swap assets.</Text>
        )}
        {!active && (
          <SwapStepper
            stage={justCompleted ? "done" : "details"}
            routed={
              justCompleted
                ? Boolean(justCompleted.terms.relay)
                : Boolean(quote?.relay) || network !== destination
            }
          />
        )}
        {!active && justCompleted && (
          <Text font="headline" color="fgPositive">
            Swap complete
          </Text>
        )}
        {awaitingSettlement && (
          <Text color="fgMuted" font="body" role="status">
            Waiting for swap finality before continuing to Circle CCTP.
          </Text>
        )}
        {onSettled && settled && (
          <Button disabled={busy} onClick={() => onSettled(settled)}>
            Continue to Circle CCTP
          </Button>
        )}
        {!active && !awaitingSettlement && !(onSettled && settled) && (
          <VStack gap={2}>
            <CdsSelect
              label="From network"
              searchable
              disabled={locked || networks.length === 0}
              value={network ?? ""}
              options={networks.map((candidate) => ({
                value: candidate.id,
                label: candidate.name,
                icon: chainIconPath(candidate.id),
              }))}
              onChange={(value) =>
                change(() => {
                  setSelectedNetwork(value);
                  setInput("");
                  setOutput("");
                  setAmount("");
                })
              }
            />
            <CdsSelect
              label="From asset"
              searchable
              disabled={locked || tokens.length === 0}
              value={from ? assetKey(from) : ""}
              options={options(tokens)}
              onChange={(value) =>
                change(() => {
                  setInput(value);
                  setAmount("");
                })
              }
            />
            {from && (
              <Text color="fgMuted" font="caption" textTransform="none">
                Cached balance:{" "}
                <PortfolioAmount>{formatWei(from.balance, from.decimals)}</PortfolioAmount>{" "}
                {from.symbol}. Live funds are checked before signing.
              </Text>
            )}
            <CdsSelect
              label="To network"
              searchable
              disabled={locked || networks.length === 0}
              value={destination ?? ""}
              options={networks.map((candidate) => ({
                value: candidate.id,
                label: candidate.name,
                icon: chainIconPath(candidate.id),
              }))}
              onChange={(value) =>
                change(() => {
                  setDestinationChoice(value);
                  setOutput("");
                })
              }
            />
            <CdsSelect
              label="To asset"
              searchable
              disabled={locked || outputs.length === 0}
              value={to ? assetKey(to) : ""}
              options={options(outputs)}
              onChange={(value) => change(() => setOutput(value))}
            />
            <AmountMaxField
              asset={from}
              baseUnits={enteredBaseUnits}
              currency={fiatCurrency}
              disabled={locked}
              label="Amount to spend"
              maxDisabled={!from}
              onChange={(value) => change(() => setAmount(value))}
              onMax={() => void maximum()}
              rate={usdExchangeRate}
              value={amount}
            />
            {from && !from.token_address && (
              <Text font="caption" color="fgMuted" textTransform="none">
                Max reserves the estimated network fee
                {network === "solana" ? " and account rent" : ""}.
              </Text>
            )}

            <SlippagePicker
              value={slippage}
              custom={customSlippage}
              disabled={locked}
              onChange={(value) => change(() => setSlippage(value))}
              onCustomChange={(value) => change(() => setCustomSlippage(value))}
            />
            {network && (!from || !to) && (
              <Text font="body">Load assets on the selected networks to request a swap route.</Text>
            )}
            <ShortcutButton
              shortcut="Q"
              shortcutLabel="Refresh quote"
              block
              variant="secondary"
              disabled={busy || !from || !to || !amount}
              onClick={getQuote}
            >
              <HStack alignItems="center" gap={1} justifyContent="center">
                <Icon aria-hidden="true" color="currentColor" name="refresh" size="s" />
                <span>Refresh quote - </span>
                <AnimatedNumber
                  ariaLive="off"
                  font="headline"
                  suffix="s"
                  value={refreshCountdown}
                />
              </HStack>
            </ShortcutButton>
            {(controller.quotes.length > 1 || cctpQuote) && (
              <VStack gap={2} role="group" aria-label="Swap routes">
                <Text font="headline">Available routes</Text>
                {cctpQuote && (
                  <Button
                    aria-pressed={cctpSelected}
                    disabled={busy}
                    onClick={() => setPreferCctp(true)}
                    variant={cctpSelected ? "primary" : "secondary"}
                  >
                    Circle CCTP: {formatWei(cctpQuote.amount_base_units, 6)} USDC
                    {topSwapOutput !== null && cctpOutput !== null && cctpOutput > topSwapOutput
                      ? " · Highest token output"
                      : ""}
                  </Button>
                )}
                {controller.quotes.map((option, index) => (
                  <VStack key={option.id} gap={1}>
                    <Button
                      variant={!cctpSelected && quote?.id === option.id ? "primary" : "secondary"}
                      aria-pressed={!cctpSelected && quote?.id === option.id}
                      disabled={busy}
                      onClick={() => {
                        setPreferCctp(false);
                        controller.selectQuote(option.id);
                      }}
                    >
                      {quoteProvider(option)}:{" "}
                      {formatWei(
                        option.quoted_output,
                        option.output_decimals,
                        option.output_decimals,
                      )}{" "}
                      {option.output_symbol}
                      {index === 0 &&
                      ((controller.quotes[1] &&
                        option.quoted_output !== controller.quotes[1].quoted_output) ||
                        (!controller.quotes[1] && cctpOutput !== null)) &&
                      (cctpOutput === null || BigInt(option.quoted_output) > cctpOutput)
                        ? " · Highest token output"
                        : ""}
                    </Button>
                    <SwapPlatformFee trade={option} assets={assets} />
                    <SwapTokenFees trade={option} />
                    <Text font="caption" color="fgMuted" textTransform="none">
                      Maximum {option.approval_required ? "approval" : "swap"} network fee:{" "}
                      {maximumNetworkFee(option)}
                      {option.approval_required ? "; swap fee reviewed after approval" : ""}
                    </Text>
                  </VStack>
                ))}
                <Text font="caption" textTransform="none" color="fgMuted">
                  Compared by output tokens after provider fees.{" "}
                  {cctpQuote ? "Network fees are separate." : "Source network fees are separate."}
                </Text>
                {network === "solana" && (
                  <Text font="caption" textTransform="none" color="fgMuted">
                    SOL fee estimates include rent for any new token accounts.
                  </Text>
                )}
              </VStack>
            )}
            {composedRoute && (
              <VStack background="bgSecondary" borderRadius={300} gap={2} padding={3}>
                <Text font="headline">
                  {composedRoute.order === "bridge_then_swap"
                    ? "Circle CCTP → swap"
                    : "Swap → Circle CCTP"}
                </Text>
                <Text font="body">
                  {composedRoute.order === "bridge_then_swap"
                    ? "Bridge USDC first. The destination swap is quoted after the transfer settles."
                    : `Swap locally first. Estimated output: ${formatWei(composedRoute.expected_usdc ?? composedRoute.bridge.amount_base_units, 6)} USDC. The transfer uses the finalized swap’s minimum output.`}
                </Text>
                <ShortcutButton
                  shortcut="E"
                  shortcutLabel="Review selected route"
                  disabled={busy}
                  onClick={() => onSelectComposition?.(composedRoute)}
                >
                  {composedRoute.order === "bridge_then_swap"
                    ? "Review USDC transfer first"
                    : "Review same-chain swap first"}
                </ShortcutButton>
              </VStack>
            )}
            {controller.unavailable.map((failure) => (
              <Text
                key={failure.provider}
                role="status"
                font="caption"
                textTransform="none"
                color="fgWarning"
              >
                {failure.provider} unavailable: {failure.error}
              </Text>
            ))}
            {cctpSelected && cctpQuote && (
              <VStack background="bgSecondary" borderRadius={300} gap={2} padding={3}>
                <Text font="headline">Circle CCTP</Text>
                <Text font="body">
                  Expected output: {formatWei(cctpQuote.amount_base_units, 6)} USDC
                </Text>
                <Text color="fgMuted" font="caption" textTransform="none">
                  Circle’s Standard transfer fee is 0 USDC. Review network fees on both chains
                  before confirming the transfer.
                </Text>
                <ShortcutButton
                  shortcut="E"
                  shortcutLabel="Continue with Circle CCTP"
                  disabled={busy}
                  onClick={() => onSelectCctp?.(cctpQuote)}
                >
                  Continue with Circle CCTP
                </ShortcutButton>
              </VStack>
            )}
            {!cctpSelected && quote && (
              <VStack background="bgSecondary" borderRadius={300} padding={3} gap={2}>
                <Text font="headline">{quoteProvider(quote)}</Text>
                <SwapRoutePreview route={quote.route} />
                <SwapPlatformFee trade={quote} assets={assets} />
                <SwapTokenFees trade={quote} />
                <Text font="headline">
                  Expected:{" "}
                  {formatWei(quote.quoted_output, quote.output_decimals, quote.output_decimals)}{" "}
                  {quote.output_symbol}
                </Text>
                <SwapFiatValue
                  baseUnits={quote.quoted_output}
                  asset={quoteOutput}
                  currency={fiatCurrency}
                  rate={usdExchangeRate}
                />
                <Text font="body">
                  Minimum received:{" "}
                  {formatWei(quote.minimum_received, quote.output_decimals, quote.output_decimals)}{" "}
                  {quote.output_symbol}
                </Text>
                <SwapFiatValue
                  baseUnits={quote.minimum_received}
                  asset={quoteOutput}
                  currency={fiatCurrency}
                  rate={usdExchangeRate}
                />
                <Text font="body">
                  Maximum {quote.approval_required ? "approval" : "swap"} network fee:{" "}
                  {maximumNetworkFee(quote, "ETH")}
                </Text>
                <SwapFiatValue
                  baseUnits={quote.approval_max_fee ?? quote.swap_max_fee ?? ""}
                  asset={quoteNative}
                  currency={fiatCurrency}
                  rate={usdExchangeRate}
                />
                {quote.approval_required && (
                  <Text font="body">
                    Approval is required first. After it finalizes, review the swap's actual network
                    fee before confirming the swap. Cancelling later does not revoke an approval
                    already sent.
                  </Text>
                )}
                <Text color="fgMuted" font="caption" textTransform="none">
                  Updates every 15 seconds. Quote expires at{" "}
                  {new Date(quote.deadline * 1000).toLocaleTimeString()}. Routing and pool fees are
                  included in the expected output.
                </Text>
                <HStack alignItems="center" gap={2}>
                  <TokenTaxWarning labels={quoteTaxLabels(assets, quote)} />
                  <Button
                    disabled={busy || quote.deadline * 1000 <= Date.now()}
                    onClick={() => {
                      if (onSettled) setStartedQuoteId(quote.id);
                      void controller.start();
                    }}
                  >
                    {quote.approval_required ? "Start approval" : "Start swap"}
                  </Button>
                </HStack>
              </VStack>
            )}
          </VStack>
        )}
        {(formError || controller.error) && (
          <Text role="alert" color="fgNegative" font="body">
            {formError ?? controller.error}
          </Text>
        )}
      </ContentCard>
      {controller.data.operations
        .filter((operation) => !operation.terminal)
        .reverse()
        .map((operation) => {
          const operationDestination =
            operation.terms.relay?.destination_network ?? operation.network;
          const prepared =
            controller.review?.operation_id === operation.id
              ? controller.review
              : operation.prepared;
          return (
            <ContentCard
              key={operation.id}
              background="bgElevation1"
              borderRadius={400}
              gap={2}
              padding={4}
            >
              <SwapStepper stage={operation.stage} routed={Boolean(operation.terms.relay)} />
              <Text as="h3" font="title3">
                {operation.progress.title}
              </Text>
              <Text font="body" color="fgMuted">
                {operation.progress.subtitle}
              </Text>
              <Text font="body">
                {formatWei(
                  operation.amount_base_units,
                  operation.terms.input_decimals,
                  operation.terms.input_decimals,
                )}{" "}
                {operation.terms.input_symbol} on{" "}
                {networkById(operation.network)?.name ?? operation.network} →{" "}
                {operation.terms.output_symbol} on{" "}
                {networkById(operationDestination)?.name ?? operationDestination}
              </Text>
              <Text font="body">
                Minimum received:{" "}
                {formatWei(
                  operation.terms.minimum_received,
                  operation.terms.output_decimals,
                  operation.terms.output_decimals,
                )}{" "}
                {operation.terms.output_symbol}
              </Text>
              <SwapFiatValue
                baseUnits={operation.terms.minimum_received}
                asset={assetForSwapToken(assets, operationDestination, operation.token_out)}
                currency={fiatCurrency}
                rate={usdExchangeRate}
              />
              <SwapTokenFees
                trade={{ api: operation.terms.api ?? null, network: operation.network }}
              />
              <SwapPlatformFee
                trade={{
                  api: operation.terms.api,
                  amount_base_units: operation.amount_base_units,
                  input_decimals: operation.terms.input_decimals,
                  network: operation.network,
                  token_in: operation.token_in,
                }}
                assets={assets}
              />
              {(operation.terms.relay || operation.terms.api) && (
                <SwapRoutePreview
                  route={operation.terms.api?.route ?? operation.terms.relay?.route ?? []}
                />
              )}
              {operation.terms.relay?.destination_hash && (
                <Text font="body">
                  Destination:{" "}
                  <ExplorerLink
                    network={operation.terms.relay.destination_network}
                    value={operation.terms.relay.destination_hash}
                    type="tx"
                  />
                </Text>
              )}
              {operation.progress.hash && (
                <Text font="body">
                  Transaction:{" "}
                  <ExplorerLink
                    network={operation.network}
                    value={operation.progress.hash}
                    type="tx"
                  />
                </Text>
              )}
              {operation.last_error && (
                <Text color="fgWarning" font="body">
                  {operation.last_error}
                </Text>
              )}
              {!operation.terminal && prepared && (
                <VStack gap={2}>
                  <Text font="body">
                    Maximum {prepared.step} network fee:{" "}
                    {formatWei(
                      prepared.max_native_fee,
                      networkById(prepared.network)?.nativeAsset.decimals ?? 18,
                      18,
                    )}{" "}
                    {networkById(prepared.network)?.nativeAsset.symbol ?? "ETH"}
                  </Text>
                  <SwapFiatValue
                    baseUnits={prepared.max_native_fee}
                    asset={assets.find(
                      (asset) => asset.network === prepared.network && asset.token_address == null,
                    )}
                    currency={fiatCurrency}
                    rate={usdExchangeRate}
                  />
                  <HStack alignItems="center" gap={2}>
                    <TokenTaxWarning labels={operationTaxLabels(assets, operation)} />
                    <Button
                      disabled={busy}
                      onClick={() => void controller.submit(operation.id, prepared.tx_hash)}
                    >
                      Confirm {prepared.step}
                    </Button>
                  </HStack>
                </VStack>
              )}
              {operation.can_prepare && !prepared && (
                <HStack alignItems="center" gap={2}>
                  <TokenTaxWarning labels={operationTaxLabels(assets, operation)} />
                  <Button disabled={busy} onClick={() => void controller.prepare(operation.id)}>
                    Prepare next transaction
                  </Button>
                </HStack>
              )}
              <HStack gap={2} flexWrap="wrap">
                {(operation.needs_sync ||
                  operation.terms.relay?.status === "failure" ||
                  operation.terms.relay?.status === "refund") && (
                  <Button
                    variant="secondary"
                    disabled={busy}
                    onClick={() => void controller.sync(operation.id)}
                  >
                    Check progress
                  </Button>
                )}
                {operation.attempt_status === "SubmissionUnknown" && (
                  <Button
                    variant="secondary"
                    disabled={busy}
                    onClick={() => void controller.submit(operation.id, operation.progress.hash)}
                  >
                    Retry saved transaction
                  </Button>
                )}
                {operation.can_cancel && (
                  <Button
                    variant="secondary"
                    disabled={busy}
                    onClick={() => void controller.cancel(operation.id)}
                  >
                    Cancel swap
                  </Button>
                )}
              </HStack>
              {operation.progress.status === "cancelled" && (
                <Text color="fgMuted" font="body">
                  No further transactions will be sent. Any completed approval remains on-chain.
                </Text>
              )}
            </ContentCard>
          );
        })}
    </VStack>
  );
}

function swapTokenKey(network: NetworkId, token: string): string {
  return assetKey({ network, token_address: token === nativeSwapToken(network) ? null : token });
}

function assetForSwapToken(assets: Asset[], network: NetworkId, token: string) {
  const key = swapTokenKey(network, token);
  return assets.find((asset) => assetKey(asset) === key);
}

function quoteTaxLabels(assets: Asset[], quote: UniswapQuote): string[] {
  return transferTaxLabelsForAssets([
    {
      asset: assetForSwapToken(assets, quote.network, quote.token_in),
      amountBaseUnits: quote.amount_base_units,
      symbol: quote.input_symbol,
      side: "Input",
    },
    {
      asset: assetForSwapToken(assets, quote.destination_network, quote.token_out),
      amountBaseUnits: quote.quoted_output,
      symbol: quote.output_symbol,
      side: "Output",
    },
  ]);
}

function operationTaxLabels(assets: Asset[], operation: UniswapOperation): string[] {
  const destination = operation.terms.relay?.destination_network ?? operation.network;
  return transferTaxLabelsForAssets([
    {
      asset: assetForSwapToken(assets, operation.network, operation.token_in),
      amountBaseUnits: operation.amount_base_units,
      symbol: operation.terms.input_symbol,
      side: "Input",
    },
    {
      asset: assetForSwapToken(assets, destination, operation.token_out),
      amountBaseUnits: operation.terms.quoted_output,
      symbol: operation.terms.output_symbol,
      side: "Output",
    },
  ]);
}
