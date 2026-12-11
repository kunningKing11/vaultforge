import { HStack, VStack } from "@coinbase/cds-web/layout";
import { Text } from "@coinbase/cds-web/typography";
import { useState } from "react";

import type {
  Asset,
  CctpComposition,
  CctpSwapQuote,
  FiatCurrency,
  NetworkId,
  WalletSession,
} from "../types";
import { BridgeView, type CctpRunner } from "./BridgeView";
import { ShortcutButton } from "./shortcuts";
import { UniswapView } from "./UniswapView";
import type { UniswapController } from "./useUniswap";

type SwapMode = "uniswap" | "cctp";

export function SwapView({
  busy,
  run,
  onSession,
  refreshPortfolio,
  assets,
  uniswap,
  enabledNetworks,
  useCryptoSymbols,
  fiatCurrency,
  usdExchangeRate,
}: {
  assets: Asset[];
  fiatCurrency: FiatCurrency;
  usdExchangeRate: number;
  enabledNetworks: NetworkId[];
  useCryptoSymbols: boolean;
  uniswap: UniswapController;
  busy: boolean;
  run: CctpRunner;
  onSession: (session: WalletSession) => void;
  refreshPortfolio: () => Promise<void>;
}) {
  const [mode, setMode] = useState<SwapMode>("uniswap");
  const [cctpPreset, setCctpPreset] = useState<CctpSwapQuote | null>(null);
  const [composition, setComposition] = useState<CctpComposition | null>(null);
  const [secondLeg, setSecondLeg] = useState(false);
  const openBridge = (quote: CctpSwapQuote) => {
    uniswap.stop();
    setCctpPreset(quote);
    setMode("cctp");
  };
  const swapPreset =
    composition && (composition.order === "swap_then_bridge" || secondLeg)
      ? composition
      : undefined;
  const backToSwap = () => {
    uniswap.stop();
    setMode("uniswap");
    setCctpPreset(null);
    setComposition(null);
    setSecondLeg(false);
  };
  return (
    <VStack gap={3}>
      {(mode === "cctp" || composition) && (
        <HStack alignItems="center" gap={2}>
          <ShortcutButton
            shortcut="B"
            shortcutLabel="Back to swap"
            variant="secondary"
            onClick={backToSwap}
          >
            Back
          </ShortcutButton>
          {composition && (
            <Text color="fgMuted" font="label2">
              Step {secondLeg ? 2 : 1} of 2 ·{" "}
              {mode === "cctp" ? "Circle CCTP transfer" : "Same-chain swap"}
            </Text>
          )}
        </HStack>
      )}
      <VStack display={mode === "uniswap" ? "flex" : "none"}>
        <UniswapView
          assets={assets}
          enabledNetworks={enabledNetworks}
          useCryptoSymbols={useCryptoSymbols}
          busy={busy}
          controller={uniswap}
          fiatCurrency={fiatCurrency}
          key={swapPreset ? swapPreset.order : "swap"}
          onSelectCctp={openBridge}
          onSelectComposition={(route) => {
            setComposition(route);
            setSecondLeg(false);
            if (route.order === "bridge_then_swap") openBridge(route.bridge);
            else uniswap.stop();
          }}
          onSettled={
            composition?.order === "swap_then_bridge" && !secondLeg
              ? (operation) => {
                  setSecondLeg(true);
                  openBridge({
                    ...composition.bridge,
                    amount_base_units: operation.terms.minimum_received,
                  });
                }
              : undefined
          }
          preset={swapPreset}
          suspended={mode !== "uniswap"}
          usdExchangeRate={usdExchangeRate}
        />
      </VStack>
      {mode === "cctp" && (
        <BridgeView
          assets={assets}
          enabledNetworks={enabledNetworks}
          busy={busy}
          onCompleted={
            composition?.order === "bridge_then_swap" && !secondLeg
              ? () => {
                  setSecondLeg(true);
                  setCctpPreset(null);
                  setMode("uniswap");
                }
              : undefined
          }
          preset={cctpPreset ?? undefined}
          run={run}
          onSession={onSession}
          refreshPortfolio={refreshPortfolio}
        />
      )}
    </VStack>
  );
}
