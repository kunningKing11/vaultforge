import type { ThemeVars } from "@coinbase/cds-common/core/theme";
import { Banner } from "@coinbase/cds-web/banner";
import { Button, IconButton } from "@coinbase/cds-web/buttons";
import { ContentCard } from "@coinbase/cds-web/cards/ContentCard";
import { ListCell } from "@coinbase/cds-web/cells/ListCell";
import {
  Checkbox,
  type CheckboxProps,
  ControlGroup,
  NativeTextArea,
  Switch,
  TextInput,
} from "@coinbase/cds-web/controls";
import { useMediaQuery } from "@coinbase/cds-web/hooks/useMediaQuery";
import { Icon as CdsIcon, type IconProps } from "@coinbase/cds-web/icons/Icon";
import { Box, Grid, HStack, VStack } from "@coinbase/cds-web/layout";
import { Sidebar, SidebarItem } from "@coinbase/cds-web/navigation";
import { Modal, PopoverPanel, PortalProvider, Tooltip } from "@coinbase/cds-web/overlays";
import { useToast } from "@coinbase/cds-web/overlays/useToast";
import { Pagination } from "@coinbase/cds-web/pagination";
import { Stepper, type StepperLabelProps } from "@coinbase/cds-web/stepper";
import {
  ComponentConfigProvider,
  MediaQueryProvider,
  ThemeProvider,
} from "@coinbase/cds-web/system";
import { Text } from "@coinbase/cds-web/typography";
import { ProgressBar } from "@coinbase/cds-web/visualizations";
import { isTauri } from "@tauri-apps/api/core";
import { writeText } from "@tauri-apps/plugin-clipboard-manager";
import { relaunch } from "@tauri-apps/plugin-process";
import { check } from "@tauri-apps/plugin-updater";
import { m } from "framer-motion";
import QRCode from "qrcode";
import {
  type ComponentProps,
  type ComponentPropsWithoutRef,
  type SubmitEventHandler,
  useCallback,
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
} from "react";

import licenseText from "../../LICENSE" with { type: "text" };
import appLogoUrl from "../../src-tauri/icons/icon.svg";
import { assetIconPath, chainIconPath, UNKNOWN_ASSET_ICON } from "../assetIcons";
import { fiatCurrencies } from "../currencies";
import {
  donationDraftForNetwork,
  donationNetworkIds,
  donationRecipientForNetwork,
  isDonationAddressPlaceholder,
} from "../donations";
import {
  cryptoDisplaySymbol,
  formatError,
  formatWei,
  money,
  moneyFormatOptions,
  shortAddress,
  toWei,
  usdToFiat,
  weiToNumber,
} from "../format";
import { networkById, networkDisplayName, networks } from "../networks";
import {
  hasValidRecoveryPhraseWordCount,
  recoveryPhraseWordCount,
  sanitizeRecoveryPhraseInput,
} from "../recoveryPhrase";
import {
  installScrollbarBehavior,
  syncHorizontalScrollbars,
  syncVerticalScrollbar,
} from "../scrollbars";
import type {
  Activity,
  Asset,
  ContactInput,
  FiatCurrency,
  NetworkId,
  QrResilience,
  RefreshWarning,
  SendDraft,
  SessionCommand,
  SignedTransaction,
  TxStatus,
  View,
  WalletRefreshResult,
  WalletSession,
} from "../types";
import { updateDownloadSize } from "../update";
import { appVersion } from "../version";
import { walletApi } from "../walletApi";
import { walletPasswordStrength } from "../walletPassword";
import { AmountMaxField } from "./AmountMaxField";
import { AnimatedNumber } from "./AnimatedNumber";
import { type AssetGroup, assetGroupChains, assetGroups } from "./assetGroups";
import { type CctpRunner } from "./BridgeView";
import { CdsSelect } from "./CdsSelect";
import { ContactsView } from "./ContactsView";
import { acceptDisclaimer, hasAcceptedDisclaimer } from "./disclaimer";
import { ExplorerLink } from "./ExplorerLink";
import { Icon } from "./Icon";
import { lowGasWarnings } from "./lowGas";
import {
  addressForNetwork,
  applyTransactionObservations,
  applyWalletSession,
  type AppState,
  assetKey,
  type ColorScheme,
  createInitialAppState,
  createSetupWizardState,
  DEFAULT_COLOR_SCHEME,
  DEFAULT_WALLET_SETTINGS,
  emptySendDraft,
  findAsset,
  isPendingTransactionActivity,
  networkLabel,
  receivePayload,
  selectedActivity,
  sendAddressPlaceholder,
  sendDraftForNetwork,
  sortAssetsForSelection,
  sortNetworksForSelection,
  transactionInclusionChanged,
  type WalletState,
} from "./model";
import { PasswordInput } from "./PasswordInput";
import { PortfolioAllocation } from "./PortfolioAllocation";
import {
  hiddenAmount,
  PortfolioAmount,
  PortfolioPrivacyProvider,
  usePortfolioPrivacy,
} from "./PortfolioPrivacy";
import { ProviderCredentials } from "./ProviderCredentials";
import { RecipientField } from "./RecipientField";
import { RelativeTime } from "./RelativeTime";
import { HorizontalScrollArea, ScrollArea, Scrollbar } from "./ScrollArea";
import { SelectionIcon } from "./SelectionIcon";
import { solanaTokenSendDetails } from "./sendReview";
import { ShortcutButton, ShortcutTooltip, useKeyboardShortcuts } from "./shortcuts";
import { SidebarAddress } from "./SidebarAddress";
import { swapFiatValue } from "./SwapFiatValue";
import { SwapView } from "./SwapView";
import { vaultForgeTheme, walletComponentConfig } from "./theme";
import { transferTaxLabels } from "./tokenTaxLabels";
import { TokenTaxWarning } from "./TokenTaxWarning";
import {
  AssetBalanceNote,
  AssetSelect,
  NativeMaxReserveNote,
  NetworkSelect,
  resolveMaxAmount,
} from "./TransferFields";
import { useTransferFeeEstimate } from "./useTransferFee";
import { type UniswapController, useUniswap } from "./useUniswap";
import { useUtxoPreview, UtxoPicker } from "./UtxoPicker";
import { VersionInformation } from "./VersionInformation";

const MINIMUM_SPLASH_DURATION_MS = 650;
const AUTO_LOCK_OPTIONS = [
  { label: "Off", value: "0" },
  { label: "5 minutes", value: "300" },
  { label: "10 minutes", value: "600" },
  { label: "15 minutes", value: "900" },
  { label: "30 minutes", value: "1800" },
  { label: "1 hour", value: "3600" },
] as const;
const DEFAULT_PORTFOLIO_REFRESH_MINUTES = "5";
const PORTFOLIO_REFRESH_VALUES = ["0", "2", DEFAULT_PORTFOLIO_REFRESH_MINUTES, "15"] as const;
const PORTFOLIO_REFRESH_OPTIONS = PORTFOLIO_REFRESH_VALUES.map((value) => ({
  label: value === "0" ? "Off" : `${value} minutes`,
  value,
}));
const PORTFOLIO_REFRESH_STORAGE_KEY = "vaultforge-portfolio-refresh-minutes";
type PortfolioRefreshMinutes = (typeof PORTFOLIO_REFRESH_VALUES)[number];
type PortfolioRefreshPreference = {
  minutes: PortfolioRefreshMinutes;
  save: (minutes: PortfolioRefreshMinutes) => void;
};

const QR_RESILIENCE_OPTIONS: ReadonlyArray<{ value: QrResilience; label: string }> = [
  { value: "L", label: "Low (~7% recovery)" },
  { value: "M", label: "Medium (~15% recovery)" },
  { value: "Q", label: "Quartile (~25% recovery)" },
  { value: "H", label: "High (~30% recovery)" },
];

const NAV_ITEMS: ReadonlyArray<{
  view: View;
  label: string;
  icon: IconProps["name"];
  shortcut: string;
}> = [
  { view: "dashboard", label: "Dashboard", icon: "home", shortcut: "D" },
  { view: "send", label: "Send", icon: "arrowUp", shortcut: "S" },
  { view: "receive", label: "Receive", icon: "arrowDown", shortcut: "R" },
  { view: "swap", label: "Swap", icon: "sendReceive", shortcut: "W" },
  { view: "contacts", label: "Contacts", icon: "peopleGroup", shortcut: "C" },
  { view: "assets", label: "Assets", icon: "portfolio", shortcut: "A" },
  { view: "activity", label: "Activity", icon: "activity", shortcut: "H" },
  { view: "settings", label: "Settings", icon: "settings", shortcut: "T" },
];

type ToastTone = "error" | "info" | "success" | "warning";

type ToastFn = (message: string, tone: ToastTone) => void;

const loadLayoutMotionFeatures = () => import("framer-motion").then(({ domMax }) => domMax);

export function VaultForgeApp() {
  const [colorScheme, setColorScheme] = useColorScheme();

  return (
    <MediaQueryProvider>
      <ThemeProvider
        activeColorScheme={colorScheme}
        motionFeatures={loadLayoutMotionFeatures}
        theme={vaultForgeTheme}
      >
        <ComponentConfigProvider value={walletComponentConfig}>
          <PortalProvider>
            <PortfolioPrivacyProvider>
              <WalletApplication colorScheme={colorScheme} setColorScheme={setColorScheme} />
            </PortfolioPrivacyProvider>
          </PortalProvider>
        </ComponentConfigProvider>
      </ThemeProvider>
    </MediaQueryProvider>
  );
}

function WalletApplication({
  colorScheme,
  setColorScheme,
}: {
  colorScheme: ColorScheme;
  setColorScheme: (scheme: ColorScheme) => void;
}) {
  useKeyboardShortcuts();
  const { show: showCdsToast } = useToast();
  const [state, setState] = useState<AppState>(createInitialAppState);
  const [sessionLoaded, setSessionLoaded] = useState(false);
  const [disclaimerAccepted, setDisclaimerAccepted] = useState(() => {
    try {
      return hasAcceptedDisclaimer(window.localStorage);
    } catch {
      return false;
    }
  });
  const [portfolioRefreshMinutes, setPortfolioRefreshMinutes] = useState<PortfolioRefreshMinutes>(
    () => {
      try {
        const stored = window.localStorage.getItem(PORTFOLIO_REFRESH_STORAGE_KEY);
        return (
          PORTFOLIO_REFRESH_OPTIONS.find((option) => option.value === stored)?.value ??
          DEFAULT_PORTFOLIO_REFRESH_MINUTES
        );
      } catch {
        return DEFAULT_PORTFOLIO_REFRESH_MINUTES;
      }
    },
  );
  const savePortfolioRefreshMinutes = (minutes: PortfolioRefreshMinutes) => {
    setPortfolioRefreshMinutes(minutes);
    try {
      if (minutes === DEFAULT_PORTFOLIO_REFRESH_MINUTES) {
        window.localStorage.removeItem(PORTFOLIO_REFRESH_STORAGE_KEY);
      } else {
        window.localStorage.setItem(PORTFOLIO_REFRESH_STORAGE_KEY, minutes);
      }
    } catch {
      // The selected interval still applies for this session.
    }
  };
  const [isOffline, setIsOffline] = useState(() => !navigator.onLine);
  const stateRef = useRef(state);
  const operationRef = useRef(false);
  const lockRequestedRef = useRef(false);
  const refreshIdRef = useRef(0);
  const activeRefreshIdRef = useRef<number | null>(null);
  const autoLockStopRef = useRef<() => void>(() => undefined);
  const lockWalletRef = useRef<() => void>(() => undefined);
  const toastRef = useRef<ToastFn>(() => undefined);

  useEffect(() => {
    stateRef.current = state;
  }, [state]);

  const toast = useCallback<ToastFn>(
    (message, tone) => {
      const variant =
        tone === "error"
          ? "bgNegative"
          : tone === "success"
            ? "bgPositive"
            : tone === "warning"
              ? "bgWarning"
              : "bgPrimary";
      showCdsToast(message, { variant });
    },
    [showCdsToast],
  );

  useEffect(() => {
    toastRef.current = toast;
  }, [toast]);

  const commitSession = useCallback((session: WalletSession) => {
    if (lockRequestedRef.current && session.has_wallet && !session.locked) return;
    setState((current) =>
      lockRequestedRef.current && session.has_wallet && !session.locked
        ? current
        : applyWalletSession(current, session),
    );
  }, []);

  const commitPortfolioRefresh = useCallback(
    ({ session, warnings }: WalletRefreshResult) => {
      const completedAt = Date.now();
      const balanceRefreshFailures = warnings
        .filter((warning) => warning.kind === "balance")
        .map((warning) => warning.subject);
      setState((current) => {
        if (lockRequestedRef.current || !session.has_wallet || session.locked) return current;
        const next = applyWalletSession(current, session);
        return {
          ...next,
          portfolio: {
            status: warnings.length > 0 ? "stale" : "idle",
            lastBalanceRefreshAt:
              balanceRefreshFailures.length === 0
                ? completedAt
                : next.portfolio.lastBalanceRefreshAt,
            balanceRefreshFailures,
          },
        };
      });
      warnings.forEach((warning) => toast(refreshWarningMessage(warning), "warning"));
    },
    [toast],
  );

  const setBusy = useCallback((busy: boolean) => {
    setState((current) => ({ ...current, operation: { busy } }));
  }, []);

  const beginOperation = useCallback(
    (command?: SessionCommand) => {
      if (operationRef.current || (lockRequestedRef.current && command !== "clear_wallet")) {
        return false;
      }
      operationRef.current = true;
      setBusy(true);
      return true;
    },
    [setBusy],
  );

  const endOperation = useCallback(() => {
    operationRef.current = false;
    setBusy(false);
  }, [setBusy]);

  const invalidatePortfolioRefresh = useCallback(() => {
    refreshIdRef.current += 1;
    activeRefreshIdRef.current = null;
    setState((current) => ({ ...current, portfolio: { ...current.portfolio, status: "idle" } }));
  }, []);

  const lockWallet = useCallback(async () => {
    if (lockRequestedRef.current) return;
    const startedOperation = beginOperation();
    lockRequestedRef.current = true;

    autoLockStopRef.current();
    invalidatePortfolioRefresh();
    setState((current) => ({
      ...current,
      dialogs: { ...current.dialogs, unlockPasswordVisible: false },
    }));

    let backendLocked = false;
    try {
      await walletApi.lockWallet();
      backendLocked = true;
      commitSession(await walletApi.getWallet());
      setState((current) => ({
        ...current,
        navigation: { currentView: "dashboard", selectedActivityId: "" },
      }));
      toast("Wallet locked.", "success");
    } catch (error) {
      if (backendLocked) {
        setState((current) => ({
          ...current,
          wallet: {
            status: "locked",
            name: current.wallet.status === "missing" ? "Wallet" : current.wallet.name,
          },
          send: { draft: emptySendDraft(), signedTransaction: null },
          navigation: { currentView: "dashboard", selectedActivityId: "" },
        }));
      } else {
        lockRequestedRef.current = false;
      }
      toast(formatError(error), "error");
    } finally {
      if (startedOperation) endOperation();
    }
  }, [beginOperation, commitSession, endOperation, invalidatePortfolioRefresh, toast]);

  lockWalletRef.current = () => void lockWallet();

  useAutoLock(state.wallet, autoLockStopRef, lockWalletRef);

  const runSessionCommand = useCallback(
    async (command: SessionCommand, action: () => Promise<WalletSession | null>) => {
      if (!beginOperation(command)) {
        if (command === "clear_wallet") {
          toast("Another operation is still running. Please wait and try deleting again.", "error");
        }
        return false;
      }
      try {
        const session = await action();
        if (session) commitSession(session);
        toast(successMessage(command), "success");
        return true;
      } catch (error) {
        toast(formatError(error), "error");
        return false;
      } finally {
        endOperation();
      }
    },
    [beginOperation, commitSession, endOperation, toast],
  );

  const runRefreshCommand = useCallback(
    async (command: SessionCommand, action: () => Promise<WalletRefreshResult>) => {
      if (!beginOperation()) return false;
      const refreshId = refreshIdRef.current;
      if (command === "refresh_portfolio") {
        setState((current) => ({
          ...current,
          portfolio: { ...current.portfolio, status: "refreshing" },
        }));
      }
      try {
        const result = await action();
        if (command === "unlock_wallet") {
          commitSession(result.session);
          result.warnings.forEach((warning) => toast(refreshWarningMessage(warning), "warning"));
        } else if (command !== "refresh_portfolio" || refreshId === refreshIdRef.current) {
          commitPortfolioRefresh(result);
        }
        toast(successMessage(command), "success");
        return true;
      } catch (error) {
        if (command === "refresh_portfolio" && refreshId === refreshIdRef.current) {
          setState((current) => ({
            ...current,
            portfolio: { ...current.portfolio, status: "stale" },
          }));
        }
        toast(formatError(error), "error");
        return false;
      } finally {
        endOperation();
      }
    },
    [beginOperation, commitPortfolioRefresh, commitSession, endOperation, toast],
  );

  const refreshPortfolioInBackground = useCallback(async () => {
    if (lockRequestedRef.current) return;
    const refreshId = ++refreshIdRef.current;
    activeRefreshIdRef.current = refreshId;
    setState((current) => ({
      ...current,
      portfolio: { ...current.portfolio, status: "refreshing" },
    }));

    try {
      const result = await walletApi.refreshPortfolio();
      if (refreshId !== refreshIdRef.current || stateRef.current.wallet.status !== "unlocked")
        return;
      commitPortfolioRefresh(result);
    } catch {
      if (refreshId === refreshIdRef.current) {
        setState((current) => ({
          ...current,
          portfolio: { ...current.portfolio, status: "stale" },
        }));
      }
    } finally {
      if (activeRefreshIdRef.current === refreshId) activeRefreshIdRef.current = null;
    }
  }, [commitPortfolioRefresh]);

  useEffect(() => {
    const handleOffline = () => setIsOffline(true);
    const handleOnline = () => {
      setIsOffline(false);
      if (stateRef.current.wallet.status === "unlocked") {
        void refreshPortfolioInBackground();
      }
    };

    window.addEventListener("offline", handleOffline);
    window.addEventListener("online", handleOnline);
    return () => {
      window.removeEventListener("offline", handleOffline);
      window.removeEventListener("online", handleOnline);
    };
  }, [refreshPortfolioInBackground]);

  const walletStatus = state.wallet.status;
  useEffect(() => {
    if (walletStatus !== "unlocked" || isOffline || portfolioRefreshMinutes === "0") return;
    const timer = window.setInterval(
      () => {
        if (!operationRef.current && activeRefreshIdRef.current === null && navigator.onLine) {
          void refreshPortfolioInBackground();
        }
      },
      Number(portfolioRefreshMinutes) * 60_000,
    );
    return () => window.clearInterval(timer);
  }, [isOffline, portfolioRefreshMinutes, refreshPortfolioInBackground, walletStatus]);

  const refreshPortfolio = useCallback(async () => {
    if (operationRef.current || activeRefreshIdRef.current !== null) return;
    invalidatePortfolioRefresh();
    const refreshId = refreshIdRef.current;
    activeRefreshIdRef.current = refreshId;
    try {
      await runRefreshCommand("refresh_portfolio", () => walletApi.refreshPortfolio());
    } finally {
      if (activeRefreshIdRef.current === refreshId) activeRefreshIdRef.current = null;
    }
  }, [invalidatePortfolioRefresh, runRefreshCommand]);

  const completeSetup = useCallback(async () => {
    const wizard = stateRef.current.onboarding;
    if (wizard.flow === "import" && !hasValidRecoveryPhraseWordCount(wizard.recoveryPhrase)) {
      toast("Recovery phrase must contain 12, 15, 18, 21, or 24 words.", "error");
      return;
    }
    if (wizard.flow === "create" && !wizard.acknowledgedBackup) {
      toast("Confirm that you backed up your recovery phrase before creating a wallet.", "error");
      return;
    }
    if (
      wizard.flow === "create" &&
      wizard.recoveryPhrase.trim().split(/\s+/).length !== wizard.wordCount
    ) {
      toast(
        "Recovery phrase length does not match your selection. Go back and regenerate it.",
        "error",
      );
      return;
    }

    const success = await runRefreshCommand(
      wizard.flow === "import" ? "import_wallet" : "create_wallet",
      () =>
        wizard.flow === "import"
          ? walletApi.importWallet({
              name: wizard.name || undefined,
              mnemonic: wizard.recoveryPhrase.trim(),
              bip39Passphrase: wizard.bip39Passphrase,
              walletPassword: wizard.walletPassword,
              fiatCurrency: wizard.fiatCurrency,
              enabledNetworks: wizard.enabledNetworks,
              autoLockTimeoutSecs: wizard.autoLockTimeoutSecs,
              useCryptoSymbols: wizard.useCryptoSymbols,
            })
          : walletApi.createWallet({
              name: wizard.name || "Primary Wallet",
              walletPassword: wizard.walletPassword,
              fiatCurrency: wizard.fiatCurrency,
              enabledNetworks: wizard.enabledNetworks,
              autoLockTimeoutSecs: wizard.autoLockTimeoutSecs,
              useCryptoSymbols: wizard.useCryptoSymbols,
              mnemonic: wizard.recoveryPhrase,
              bip39Passphrase: wizard.bip39Passphrase,
            }),
    );

    if (success) {
      setState((current) => ({ ...current, onboarding: createSetupWizardState() }));
    }
  }, [runRefreshCommand, toast]);

  const unlockWallet = useCallback(
    async (walletPassword: string) => {
      if (operationRef.current) return false;
      lockRequestedRef.current = false;
      const success = await runRefreshCommand("unlock_wallet", () =>
        walletApi.unlockWallet({ walletPassword }),
      );
      if (!success) lockRequestedRef.current = true;
      if (success) {
        setState((current) => ({
          ...current,
          dialogs: { ...current.dialogs, deleteWallet: { step: "idle", secondsRemaining: 10 } },
        }));
        void refreshPortfolioInBackground();
      }
      return success;
    },
    [refreshPortfolioInBackground, runRefreshCommand],
  );

  const signTransfer = useCallback(
    async (draft: SendDraft): Promise<SignedTransaction | null> => {
      const wallet = stateRef.current.wallet;
      const selectedNetwork = networkById(draft.network);
      if (wallet.status !== "unlocked" || !selectedNetwork) {
        toast("Please select a supported network.", "error");
        return null;
      }
      if (
        draft.destinationTag !== null &&
        (!Number.isInteger(draft.destinationTag) ||
          draft.destinationTag < 0 ||
          draft.destinationTag > 0xffff_ffff)
      ) {
        toast("Destination tag must be an integer from 0 to 4,294,967,295.", "error");
        return null;
      }
      if (draft.destinationTag !== null && draft.network !== "xrpl") {
        toast("Destination tags are only supported for XRP Ledger payments.", "error");
        return null;
      }

      const asset = findAsset(wallet.assets, draft);
      if (!asset) {
        toast("Selected asset is no longer available.", "error");
        return null;
      }
      if (!beginOperation()) return null;

      try {
        const signedTransaction = await walletApi.signTransaction({
          to: draft.to,
          symbol: asset.symbol,
          network: draft.network,
          tokenAddress: draft.token_address,
          amount: toWei(draft.amount || "0", asset.decimals),
          note: draft.note,
          destinationTag: draft.destinationTag,
          utxoCount: draft.network === "bitcoin" ? draft.utxoCount : null,
        });
        if (!lockRequestedRef.current && stateRef.current.wallet.status === "unlocked") {
          return signedTransaction;
        }
        await walletApi.cancelSignedTransaction({
          network: signedTransaction.network,
          from: signedTransaction.from,
          nonce: signedTransaction.nonce,
        });
      } catch (error) {
        toast(formatError(error), "error");
      } finally {
        endOperation();
      }
      return null;
    },
    [beginOperation, endOperation, toast],
  );

  const signTransaction = useCallback(
    async (draft: SendDraft) => {
      setState((current) => ({
        ...current,
        send: { ...current.send, draft },
      }));
      const signedTransaction = await signTransfer(draft);
      if (!signedTransaction) return;
      setState((current) => ({
        ...current,
        send: { ...current.send, signedTransaction },
      }));
      toast("Transaction signed locally.", "success");
    },
    [signTransfer, toast],
  );

  const broadcastSignedTransfer = useCallback(
    async (signed: SignedTransaction) => {
      if (!window.confirm("Broadcast this signed transaction to the chain RPC?")) return false;
      return runSessionCommand("send_transaction", () => walletApi.sendTransaction({ signed }));
    },
    [runSessionCommand],
  );

  const broadcastSignedTransaction = useCallback(async () => {
    const signed = stateRef.current.send.signedTransaction;
    if (!signed) return;
    const success = await broadcastSignedTransfer(signed);
    if (success) {
      setState((current) => ({
        ...current,
        send: { draft: emptySendDraft(), signedTransaction: null },
      }));
    }
  }, [broadcastSignedTransfer]);

  const cancelSignedTransfer = useCallback(
    async (signed: SignedTransaction) => {
      if (!beginOperation()) return false;
      try {
        await walletApi.cancelSignedTransaction({
          network: signed.network,
          from: signed.from,
          nonce: signed.nonce,
        });
        toast("Signed transaction canceled.", "success");
        return true;
      } catch (error) {
        toast(formatError(error), "error");
        return false;
      } finally {
        endOperation();
      }
    },
    [beginOperation, endOperation, toast],
  );

  const cancelSignedTransaction = useCallback(async () => {
    const signed = stateRef.current.send.signedTransaction;
    if (!signed) return;
    const success = await cancelSignedTransfer(signed);
    if (success) {
      setState((current) => ({
        ...current,
        send: { ...current.send, signedTransaction: null },
      }));
    }
  }, [cancelSignedTransfer]);

  const runCctp = useCallback(
    async <T,>(action: () => Promise<T>, options?: { silent?: boolean }): Promise<T | null> => {
      if (stateRef.current.wallet.status !== "unlocked" || !beginOperation()) return null;
      try {
        const result = await action();
        return lockRequestedRef.current ? null : result;
      } catch (error) {
        if (!options?.silent) toast(formatError(error), "error");
        return null;
      } finally {
        endOperation();
      }
    },
    [beginOperation, endOperation, toast],
  );

  const uniswap = useUniswap({
    active: state.wallet.status === "unlocked" && state.navigation.currentView === "swap",
    walletKey:
      state.wallet.status === "unlocked"
        ? `${state.wallet.name}:${state.wallet.addresses.evm}`
        : state.wallet.status,
    run: runCctp,
    onSession: commitSession,
  });

  const runSettingsCommand = useCallback(
    async (
      command: "update_wallet_settings" | "reset_wallet_settings",
      action: () => Promise<WalletSession>,
    ) => {
      if (!beginOperation()) return null;
      try {
        const session = await action();
        commitSession(session);
        toast(successMessage(command), "success");
        return session;
      } catch (error) {
        toast(formatError(error), "error");
        return null;
      } finally {
        endOperation();
      }
    },
    [beginOperation, commitSession, endOperation, toast],
  );

  const saveWalletSettings = useCallback(
    (settings: Parameters<typeof walletApi.updateWalletSettings>[0]) =>
      runSettingsCommand("update_wallet_settings", () => walletApi.updateWalletSettings(settings)),
    [runSettingsCommand],
  );

  const resetWalletSettings = useCallback(
    () => runSettingsCommand("reset_wallet_settings", () => walletApi.resetWalletSettings()),
    [runSettingsCommand],
  );

  const saveContact = useCallback(
    (contact: ContactInput) =>
      runSessionCommand("save_contact", () => walletApi.saveContact(contact)),
    [runSessionCommand],
  );

  const deleteContact = useCallback(
    (id: string, skipConfirmation: boolean) =>
      runSessionCommand("delete_contact", () => walletApi.deleteContact({ id, skipConfirmation })),
    [runSessionCommand],
  );

  const clearWallet = useCallback(async () => {
    invalidatePortfolioRefresh();
    const success = await runSessionCommand("clear_wallet", () => walletApi.clearWallet());
    if (success) {
      lockRequestedRef.current = false;
      setState((current) => ({
        ...current,
        navigation: { currentView: "dashboard", selectedActivityId: "" },
        onboarding: createSetupWizardState(),
        send: { draft: emptySendDraft(), signedTransaction: null },
        dialogs: { ...current.dialogs, deleteWallet: { step: "idle", secondsRemaining: 10 } },
      }));
    } else {
      setState((current) => ({
        ...current,
        dialogs: { ...current.dialogs, deleteWallet: { step: "confirm", secondsRemaining: 10 } },
      }));
    }
  }, [invalidatePortfolioRefresh, runSessionCommand]);

  useDeleteCountdown(state.dialogs.deleteWallet.step, clearWallet, setState);
  usePendingTransactionPolling(state.wallet, setState, refreshPortfolioInBackground);
  useScrollbarSync();

  useEffect(() => {
    let cancelled = false;
    const startedAt = performance.now();

    async function loadSession() {
      setBusy(true);
      if (!isTauri()) {
        setBusy(false);
        setSessionLoaded(true);
        return;
      }
      try {
        const session = await walletApi.getWallet();
        if (!cancelled) commitSession(session);
      } catch (error) {
        if (!cancelled) toastRef.current(formatError(error), "error");
      } finally {
        const remaining = MINIMUM_SPLASH_DURATION_MS - (performance.now() - startedAt);
        if (remaining > 0)
          await new Promise<void>((resolve) => window.setTimeout(resolve, remaining));
        if (!cancelled) {
          setBusy(false);
          setSessionLoaded(true);
        }
      }
    }

    void loadSession();
    return () => {
      cancelled = true;
    };
  }, [commitSession, setBusy]);

  const selectView = useCallback((view: View) => {
    setState((current) => ({
      ...current,
      navigation: { ...current.navigation, currentView: view },
    }));
  }, []);

  const copyText = useCallback(
    async (value: string, message: string) => {
      try {
        await writeText(value);
        toast(message, "success");
      } catch (error) {
        toast(formatError(error), "error");
      }
    },
    [toast],
  );

  const checkForUpdates = useCallback(async () => {
    if (!isTauri()) {
      toast("Update checks are available in the desktop app.", "info");
      return;
    }
    if (!beginOperation()) return;
    try {
      const update = await check();
      if (!update) {
        toast(`VaultForge is up to date (v${appVersion}).`, "info");
        return;
      }
      const notes = update.body ? `\n\nRelease notes:\n${update.body}` : "";
      const size = await updateDownloadSize(update.rawJson);
      const sizeText = size === null ? "Size unknown" : `${(size / 1024 ** 2).toFixed(1)} MiB`;
      if (
        !window.confirm(
          `VaultForge v${update.version} is available (current installed version is v${appVersion}).\nDownload size: ${sizeText}.${notes}\n\nInstall and restart now?`,
        )
      ) {
        return;
      }
      toast(`Downloading VaultForge ${update.version}…`, "info");
      await update.downloadAndInstall((event) => {
        if (event.event === "Finished") toast("Update downloaded. Installing…", "info");
      });
      await relaunch();
    } catch (error) {
      toast(formatError(error), "error");
    } finally {
      endOperation();
    }
  }, [beginOperation, endOperation, toast]);

  return (
    <Box background="bg" className="app">
      {state.operation.busy && <LoadingBar />}
      {!sessionLoaded ? (
        <SplashScreen />
      ) : !disclaimerAccepted ? (
        <FirstRunDisclaimer
          onAccept={() => {
            try {
              if (acceptDisclaimer(window.localStorage)) {
                setDisclaimerAccepted(true);
                return;
              }
            } catch {
              // Accessing localStorage itself can fail when storage is disabled.
            }
            toast("Unable to save acknowledgment. Check that app storage is available.", "error");
          }}
        />
      ) : state.wallet.status === "missing" ? (
        <OnboardingView
          colorScheme={colorScheme}
          completeSetup={completeSetup}
          setColorScheme={setColorScheme}
          setState={setState}
          state={state}
          toast={toast}
        />
      ) : state.wallet.status === "locked" ? (
        <LockedView
          busy={state.operation.busy}
          onDelete={() =>
            setState((current) => ({
              ...current,
              dialogs: {
                ...current.dialogs,
                deleteWallet: { step: "confirm", secondsRemaining: 10 },
              },
            }))
          }
          onUnlock={unlockWallet}
        />
      ) : (
        <WalletShell
          checkForUpdates={checkForUpdates}
          clearWallet={() =>
            setState((current) => ({
              ...current,
              dialogs: {
                ...current.dialogs,
                deleteWallet: { step: "confirm", secondsRemaining: 10 },
              },
            }))
          }
          colorScheme={colorScheme}
          copyText={copyText}
          isOffline={isOffline}
          onBroadcast={broadcastSignedTransaction}
          onBroadcastDonation={broadcastSignedTransfer}
          onCancelDonation={cancelSignedTransfer}
          onCancelSignedTransaction={cancelSignedTransaction}
          onLock={() => void lockWallet()}
          onRefresh={() => void refreshPortfolio()}
          onSign={signTransaction}
          onSignDonation={signTransfer}
          onResetSettings={resetWalletSettings}
          onSaveSettings={saveWalletSettings}
          portfolioRefresh={{ minutes: portfolioRefreshMinutes, save: savePortfolioRefreshMinutes }}
          onSaveContact={saveContact}
          onDeleteContact={deleteContact}
          runCctp={runCctp}
          onCctpSession={commitSession}
          refreshPortfolioInBackground={refreshPortfolioInBackground}
          uniswap={uniswap}
          selectView={selectView}
          setColorScheme={setColorScheme}
          setState={setState}
          state={state}
          toast={toast}
        />
      )}
      <DeleteWalletDialog setState={setState} state={state} />
      <PageScrollbar />
    </Box>
  );
}

function FirstRunDisclaimer({ onAccept }: { onAccept: () => void }) {
  const [acknowledged, setAcknowledged] = useState(false);
  const [licenseVisible, setLicenseVisible] = useState(false);

  return (
    <Box
      alignItems="center"
      display="flex"
      justifyContent="center"
      minHeight="100dvh"
      padding={3}
      width="100%"
    >
      <ContentCard
        background="bgElevation1"
        borderRadius={400}
        gap={3}
        maxWidth="640px"
        padding={4}
        width="100%"
      >
        <VStack gap={1}>
          <Text color="fgWarning" font="label2">
            Before you continue
          </Text>
          <Text as="h1" font="title1">
            Understand the risks
          </Text>
        </VStack>
        <VStack gap={2}>
          <Text as="p" font="body">
            VaultForge is a self-custody wallet. You are responsible for safeguarding your recovery
            phrase and verifying every transaction. Lost credentials, mistakes, software defects, or
            security vulnerabilities can result in irreversible loss of funds.
          </Text>
          <Text as="p" color="fgMuted" font="body">
            VaultForge is licensed under the MIT License and provided “as is,” without warranty. The
            license disclaims liability for losses arising from use of the software, including lost
            funds, to the extent permitted by applicable law.
          </Text>
          <ShortcutButton
            shortcut="I"
            shortcutLabel="View license"
            onClick={() => setLicenseVisible(true)}
            variant="secondary"
          >
            Read MIT License
          </ShortcutButton>
        </VStack>
        <Checkbox
          checked={acknowledged}
          onChange={(event) => setAcknowledged(event.target.checked)}
        >
          I understand these risks and want to continue.
        </Checkbox>
        <ShortcutButton
          shortcut="N"
          shortcutLabel="Accept risk acknowledgment"
          block
          disabled={!acknowledged}
          onClick={onAccept}
          variant="primary"
        >
          Continue
        </ShortcutButton>
      </ContentCard>
      <WalletDialog
        accessibilityLabel="MIT License"
        onRequestClose={() => setLicenseVisible(false)}
        visible={licenseVisible}
      >
        <VStack flexGrow={1} gap={3} minHeight={0} width="100%">
          <Text as="h2" font="title2">
            MIT License
          </Text>
          <ScrollArea
            flex
            label="Scroll MIT License vertically"
            maxHeight="60dvh"
            scrollbarPlacement="gutter"
          >
            <VStack gap={2}>
              {licenseText
                .trim()
                .split(/\n\s*\n/)
                .map((paragraph) => (
                  <Text as="p" font="body" key={paragraph}>
                    {paragraph}
                  </Text>
                ))}
            </VStack>
          </ScrollArea>
          <ShortcutButton
            shortcut="B"
            shortcutLabel="Close license"
            block
            onClick={() => setLicenseVisible(false)}
            variant="secondary"
          >
            Close
          </ShortcutButton>
        </VStack>
      </WalletDialog>
    </Box>
  );
}

function useColorScheme(): [ColorScheme, (scheme: ColorScheme) => void] {
  const [colorScheme, setColorSchemeState] = useState<ColorScheme>(() => {
    const stored = window.localStorage.getItem("vaultforge-color-scheme");
    return stored === "light" || stored === "dark" ? stored : DEFAULT_COLOR_SCHEME;
  });
  const setColorScheme = useCallback((scheme: ColorScheme) => {
    window.localStorage.setItem("vaultforge-color-scheme", scheme);
    setColorSchemeState(scheme);
  }, []);
  return [colorScheme, setColorScheme];
}

function useAutoLock(
  wallet: WalletState,
  stopRef: React.RefObject<() => void>,
  lockRef: React.RefObject<() => void>,
) {
  useEffect(() => {
    let timer: number | null = null;
    let lastActivity = Date.now();
    const timeoutMs = wallet.status === "unlocked" ? (wallet.autoLockTimeoutSecs ?? 0) * 1000 : 0;

    const stop = () => {
      if (timer !== null) {
        window.clearTimeout(timer);
        timer = null;
      }
    };
    const schedule = () => {
      stop();
      if (!timeoutMs) return;
      const remaining = timeoutMs - (Date.now() - lastActivity);
      timer = window.setTimeout(
        () => {
          if (remaining <= 0) lockRef.current();
          else schedule();
        },
        Math.max(0, remaining),
      );
    };
    const recordActivity = () => {
      lastActivity = Date.now();
      schedule();
    };

    stopRef.current = stop;
    if (timeoutMs) {
      schedule();
      document.addEventListener("click", recordActivity);
      document.addEventListener("keydown", recordActivity);
    }
    return () => {
      stop();
      document.removeEventListener("click", recordActivity);
      document.removeEventListener("keydown", recordActivity);
    };
  }, [
    lockRef,
    stopRef,
    wallet.status,
    wallet.status === "unlocked" ? wallet.autoLockTimeoutSecs : 0,
  ]);
}

function useDeleteCountdown(
  step: AppState["dialogs"]["deleteWallet"]["step"],
  clearWallet: () => Promise<void>,
  setState: React.Dispatch<React.SetStateAction<AppState>>,
) {
  useEffect(() => {
    if (step === "deleting") {
      void clearWallet();
      return;
    }
    if (step !== "countdown") return;
    let seconds = 10;
    const timer = window.setInterval(() => {
      seconds -= 1;
      if (seconds <= 0) {
        window.clearInterval(timer);
        setState((current) => ({
          ...current,
          dialogs: {
            ...current.dialogs,
            deleteWallet: { step: "deleting", secondsRemaining: 0 },
          },
        }));
        return;
      }
      setState((current) => ({
        ...current,
        dialogs: {
          ...current.dialogs,
          deleteWallet: { step: "countdown", secondsRemaining: seconds },
        },
      }));
    }, 1_000);
    return () => window.clearInterval(timer);
  }, [clearWallet, setState, step]);
}

function usePendingTransactionPolling(
  wallet: WalletState,
  setState: React.Dispatch<React.SetStateAction<AppState>>,
  onSettled: () => void,
) {
  const walletRef = useRef(wallet);
  useEffect(() => {
    walletRef.current = wallet;
  }, [wallet]);

  const hasPending =
    wallet.status === "unlocked" && wallet.activity.some(isPendingTransactionActivity);

  useEffect(() => {
    if (!hasPending) return;
    let polling = false;
    const poll = async () => {
      if (polling) return;
      polling = true;
      try {
        const currentWallet = walletRef.current;
        if (currentWallet.status !== "unlocked") return;
        const pending = currentWallet.activity.filter(isPendingTransactionActivity);
        const changes = await Promise.all(
          pending.map(async (item) => {
            try {
              return [
                item.id,
                await walletApi.checkTransactionStatus({
                  txHash: item.hash!,
                  network: item.network!,
                }),
              ] as const;
            } catch {
              return null;
            }
          }),
        );
        const successful = changes.filter(
          (entry): entry is readonly [string, TxStatus | null] => entry !== null,
        );
        const observations = new Map<string, TxStatus>(
          successful.filter((entry): entry is readonly [string, TxStatus] => entry[1] !== null),
        );
        const missingReceipts = new Set(
          successful.filter((entry) => entry[1] === null).map((entry) => entry[0]),
        );
        if (successful.length === 0) return;
        const settled = pending.some((item) => {
          const observation = observations.get(item.id);
          return observation
            ? transactionInclusionChanged(item.tx_status, observation)
            : missingReceipts.has(item.id) && !!item.tx_status;
        });
        setState((current) => {
          if (current.wallet.status !== "unlocked") return current;
          return {
            ...current,
            wallet: {
              ...current.wallet,
              activity: applyTransactionObservations(
                current.wallet.activity,
                pending,
                observations,
                missingReceipts,
              ),
            },
          };
        });
        if (settled) void onSettled();
      } finally {
        polling = false;
      }
    };
    const timer = window.setInterval(() => void poll(), 10_000);
    return () => window.clearInterval(timer);
  }, [hasPending, onSettled, setState]);
}

function useScrollbarSync() {
  useEffect(() => {
    installScrollbarBehavior();
  }, []);
  useLayoutEffect(() => {
    syncHorizontalScrollbars();
    syncVerticalScrollbar();
  });
}

function OnboardingView({
  colorScheme,
  completeSetup,
  setColorScheme,
  setState,
  state,
  toast,
}: {
  colorScheme: ColorScheme;
  completeSetup: () => Promise<void>;
  setColorScheme: (scheme: ColorScheme) => void;
  setState: React.Dispatch<React.SetStateAction<AppState>>;
  state: AppState;
  toast: ToastFn;
}) {
  const wizard = state.onboarding;

  const updateWizard = (update: (current: AppState["onboarding"]) => AppState["onboarding"]) => {
    setState((current) => ({ ...current, onboarding: update(current.onboarding) }));
  };
  const chooseFlow = (flow: "create" | "import") => {
    updateWizard((current) => ({
      ...current,
      flow,
      step: 2,
      recoveryPhrase: "",
      bip39Passphrase: "",
      recoveryPhraseVisible: false,
      acknowledgedBackup: false,
    }));
  };
  const goBack = () =>
    updateWizard((current) => ({ ...current, step: Math.max(1, current.step - 1) }));
  const goNext = async () => {
    const current = state.onboarding;
    if (current.step === 2) {
      if (current.walletPassword.length < 8) {
        toast("Wallet password must be at least 8 characters.", "error");
        return;
      }
      if (current.walletPassword !== current.confirmWalletPassword) {
        toast("Wallet passwords do not match.", "error");
        return;
      }
      if (!walletPasswordStrength(current.walletPassword).meetsPolicy) {
        toast("Use a stronger wallet password to continue.", "error");
        return;
      }
    }
    if (current.step === 4 && current.enabledNetworks.length === 0) {
      toast("Enable at least one network.", "error");
      return;
    }
    if (current.step >= 5) {
      await completeSetup();
      return;
    }
    const phraseWordCount = current.recoveryPhrase.trim().split(/\s+/).filter(Boolean).length;
    if (current.step === 3 && current.flow === "create" && phraseWordCount !== current.wordCount) {
      try {
        const recoveryPhrase = await walletApi.generateMnemonic(current.wordCount);
        updateWizard((wizardState) =>
          wizardState.wordCount === current.wordCount && wizardState.flow === "create"
            ? {
                ...wizardState,
                recoveryPhrase,
                recoveryPhraseVisible: false,
                acknowledgedBackup: false,
                step: 4,
              }
            : wizardState,
        );
      } catch {
        toast("Failed to generate recovery phrase.", "error");
      }
      return;
    }
    updateWizard((wizardState) => ({ ...wizardState, step: wizardState.step + 1 }));
  };

  return (
    <Box className="onboarding">
      <VStack alignSelf="center" className="onboarding-intro" gap={4} padding={4}>
        <Text as="h1" className="onboarding-brand-title" font="display2">
          VaultForge
        </Text>
        <Text as="p" color="fgMuted" font="title2">
          Local-first, multichain self-custody wallet.
        </Text>
        <Grid columnMin="170px" gap={2}>
          <InfoCard
            body="Encrypted wallet storage and Rust-backed signing."
            title="Local control"
          />
          <InfoCard
            body="Provider-derived balances and network-aware transfers."
            title="Real chain data"
          />
          <InfoCard body="Bitcoin, EVM, Solana, Tron, and XRP Ledger paths." title="Multichain" />
        </Grid>
      </VStack>
      <ContentCard
        alignSelf="center"
        background="bgElevation1"
        borderRadius={400}
        className="onboarding-card"
        gap={3}
        padding={4}
      >
        <HStack alignItems="center" justifyContent="space-between">
          <VStack gap={0.5}>
            <Text color="fgMuted" font="label2">
              Wallet setup
            </Text>
            <Text as="h2" font="title1">
              {setupTitle(wizard.step, wizard.flow)}
            </Text>
          </VStack>
          <ColorSchemeToggle colorScheme={colorScheme} setColorScheme={setColorScheme} />
        </HStack>
        <SetupProgress step={wizard.step} />
        {wizard.step === 1 && <SetupChoice onChoose={chooseFlow} />}
        {wizard.step === 2 && <SetupIdentity updateWizard={updateWizard} wizard={wizard} />}
        {wizard.step === 3 && <SetupRecovery updateWizard={updateWizard} wizard={wizard} />}
        {wizard.step === 4 && <SetupPreferences updateWizard={updateWizard} wizard={wizard} />}
        {wizard.step === 5 && <SetupConfirm updateWizard={updateWizard} wizard={wizard} />}
        {wizard.step > 1 && (
          <SetupActions
            onBack={goBack}
            onNext={() => void goNext()}
            submitLabel={
              wizard.step === 5
                ? wizard.flow === "import"
                  ? "Import wallet"
                  : "Create wallet"
                : "Next"
            }
          />
        )}
      </ContentCard>
    </Box>
  );
}

function LockedView({
  busy,
  onDelete,
  onUnlock,
}: {
  busy: boolean;
  onDelete: () => void;
  onUnlock: (walletPassword: string) => Promise<boolean>;
}) {
  const [walletPassword, setWalletPassword] = useState("");
  const submit: SubmitEventHandler<HTMLFormElement> = (event) => {
    event.preventDefault();
    void onUnlock(walletPassword).then((success) => {
      if (success) setWalletPassword("");
    });
  };

  return (
    <Box className="app locked-layout" padding={3}>
      <ContentCard
        background="bgElevation1"
        borderRadius={400}
        gap={3}
        maxWidth="460px"
        padding={4}
        width="100%"
      >
        <VStack alignItems="center" color="fgMuted" gap={1}>
          <Icon aria-hidden="true" color="fg" name="lock" size="l" />
          <Text color="currentColor" font="label2">
            Wallet locked
          </Text>
          <Text as="h1" font="title1">
            Unlock VaultForge
          </Text>
          <Text color="fgMuted" font="body" textAlign="center">
            Enter wallet password to access locally encrypted wallet session.
          </Text>
        </VStack>
        <form onSubmit={submit}>
          <VStack gap={2}>
            <PasswordInput
              autoComplete="current-password"
              label="Wallet password"
              onChange={setWalletPassword}
              required
              value={walletPassword}
            />
            <ShortcutButton
              shortcut="U"
              shortcutLabel="Unlock wallet"
              block
              loading={busy}
              type="submit"
            >
              Unlock wallet
            </ShortcutButton>
          </VStack>
        </form>
        <Box borderedTop paddingTop={3}>
          <VStack gap={2}>
            <Text color="fgNegative" font="label1">
              Danger zone
            </Text>
            <Text color="fgMuted" font="body">
              Delete only after verifying recovery phrase backup.
            </Text>
            <Button block onClick={onDelete} variant="negative">
              Delete stored wallet
            </Button>
          </VStack>
        </Box>
      </ContentCard>
    </Box>
  );
}

function WalletDialog({
  children,
  styles,
  visible = true,
  ...props
}: Omit<ComponentProps<typeof Modal>, "visible"> & { visible?: boolean }) {
  return (
    <Modal
      background="bgElevation2"
      borderRadius={400}
      padding={4}
      focusTabIndexElements
      {...props}
      styles={{ ...styles, overlay: { position: "fixed", ...styles?.overlay } }}
      visible={visible}
    >
      {children}
    </Modal>
  );
}

function WalletShell({
  checkForUpdates,
  clearWallet,
  colorScheme,
  copyText,
  isOffline,
  onBroadcast,
  onBroadcastDonation,
  onCancelDonation,
  onCancelSignedTransaction,
  onLock,
  onRefresh,
  onSign,
  onSignDonation,
  onResetSettings,
  onSaveSettings,
  portfolioRefresh,
  onSaveContact,
  onDeleteContact,
  runCctp,
  onCctpSession,
  refreshPortfolioInBackground,
  uniswap,
  selectView,
  setColorScheme,
  setState,
  state,
  toast,
}: {
  checkForUpdates: () => Promise<void>;
  clearWallet: () => void;
  colorScheme: ColorScheme;
  copyText: (value: string, message: string) => Promise<void>;
  isOffline: boolean;
  onBroadcast: () => Promise<void>;
  onBroadcastDonation: (signed: SignedTransaction) => Promise<boolean>;
  onCancelDonation: (signed: SignedTransaction) => Promise<boolean>;
  onCancelSignedTransaction: () => Promise<void>;
  onLock: () => void;
  onRefresh: () => void;
  onSign: (draft: SendDraft) => Promise<void>;
  onSignDonation: (draft: SendDraft) => Promise<SignedTransaction | null>;
  onResetSettings: () => Promise<WalletSession | null>;
  onSaveSettings: (
    settings: Parameters<typeof walletApi.updateWalletSettings>[0],
  ) => Promise<WalletSession | null>;
  portfolioRefresh: PortfolioRefreshPreference;
  onSaveContact: (contact: ContactInput) => Promise<boolean>;
  onDeleteContact: (id: string, skipConfirmation: boolean) => Promise<boolean>;
  runCctp: CctpRunner;
  onCctpSession: (session: WalletSession) => void;
  refreshPortfolioInBackground: () => Promise<void>;
  uniswap: UniswapController;
  selectView: (view: View) => void;
  setColorScheme: (scheme: ColorScheme) => void;
  setState: React.Dispatch<React.SetStateAction<AppState>>;
  state: AppState;
  toast: ToastFn;
}) {
  const wallet = state.wallet;
  const isSidebarCollapsed = useMediaQuery("(max-width: 1199px)");
  const [settingsDirty, setSettingsDirty] = useState(false);
  const [pendingView, setPendingView] = useState<View | null>(null);
  const [donationVisible, setDonationVisible] = useState(false);
  const onSettingsDirtyChange = useCallback((dirty: boolean) => {
    setSettingsDirty(dirty);
    if (!dirty) setPendingView(null);
  }, []);

  const requestView = (view: View) => {
    if (view === state.navigation.currentView) return;
    if (state.navigation.currentView === "settings" && settingsDirty) {
      setPendingView(view);
    } else {
      selectView(view);
    }
  };

  if (wallet.status !== "unlocked") return null;

  return (
    <div className={`shell${isSidebarCollapsed ? " shell-sidebar-collapsed" : ""}`}>
      <aside className="sidebar" data-scroll-container="">
        <Sidebar
          accessibilityLabel="Wallet sections"
          background="bgElevation1"
          borderedEnd={false}
          borderRadius={400}
          className="sidebar-scroll"
          collapsed={isSidebarCollapsed}
          data-vertical-scroll=""
          id="wallet-sidebar-scroll"
          elevation={1}
          height="100%"
          justifyContent="start"
          logo={(collapsed) => (
            <HStack alignItems="center" gap={2} justifyContent={collapsed ? "center" : undefined}>
              <Icon aria-hidden="true" color="fg" name="wallet" size="l" />
              {!collapsed && <Text font="title3">{wallet.name}</Text>}
            </HStack>
          )}
          position="relative"
          renderEnd={
            isSidebarCollapsed
              ? undefined
              : () => <AddressList copyText={copyText} wallet={wallet} />
          }
          styles={{
            content: isSidebarCollapsed
              ? { alignItems: "center", marginInlineStart: 0 }
              : undefined,
            end: { width: "100%", paddingTop: 16, flexShrink: 0 },
            logo: isSidebarCollapsed ? { alignItems: "center", paddingInlineStart: 0 } : undefined,
          }}
          width="100%"
        >
          {NAV_ITEMS.map((item) => (
            <ShortcutTooltip
              key={item.view}
              label={item.label}
              placement="right"
              shortcut={item.shortcut}
            >
              <SidebarItem
                accessibilityLabel={item.label}
                active={state.navigation.currentView === item.view}
                Component={SidebarItemContent}
                icon={item.icon}
                onClick={() => requestView(item.view)}
                title={item.label}
              />
            </ShortcutTooltip>
          ))}
        </Sidebar>
        <Scrollbar
          className="vertical-scrollbar vertical-scrollbar-inset"
          controls="wallet-sidebar-scroll"
          label="Scroll sidebar vertically"
          orientation="vertical"
          target="sidebar"
        />
      </aside>
      <nav aria-label="Wallet sections" className="mobile-nav">
        {NAV_ITEMS.map((item) => (
          <ShortcutButton
            accessibilityLabel={item.label}
            aria-current={state.navigation.currentView === item.view ? "page" : undefined}
            background={state.navigation.currentView === item.view ? "transparent" : undefined}
            className="mobile-nav-button"
            key={item.view}
            onClick={() => requestView(item.view)}
            shortcut={item.shortcut}
            shortcutLabel={item.label}
            start={
              <>
                {state.navigation.currentView === item.view && (
                  <NavSelectionIndicator surface="mobile" />
                )}
                <Icon aria-hidden="true" color="currentColor" name={item.icon} />
              </>
            }
            variant={state.navigation.currentView === item.view ? "primary" : "secondary"}
          >
            <span className="mobile-nav-label">{item.label}</span>
          </ShortcutButton>
        ))}
      </nav>
      <main className="main">
        <TopBar
          isOffline={isOffline}
          onLock={onLock}
          onRefresh={onRefresh}
          selectView={requestView}
          state={state}
          wallet={wallet}
        />
        <div className="main-scroll" data-main-scroll id="wallet-main-scroll">
          <WalletView
            checkForUpdates={checkForUpdates}
            clearWallet={clearWallet}
            colorScheme={colorScheme}
            copyText={copyText}
            onBroadcast={onBroadcast}
            onCancelSignedTransaction={onCancelSignedTransaction}
            onOpenDonation={() => setDonationVisible(true)}
            onSign={onSign}
            onResetSettings={onResetSettings}
            onSaveSettings={onSaveSettings}
            portfolioRefresh={portfolioRefresh}
            onSettingsDirtyChange={onSettingsDirtyChange}
            onSaveContact={onSaveContact}
            onDeleteContact={onDeleteContact}
            runCctp={runCctp}
            onCctpSession={onCctpSession}
            refreshPortfolioInBackground={refreshPortfolioInBackground}
            uniswap={uniswap}
            selectView={requestView}
            setColorScheme={setColorScheme}
            setState={setState}
            state={state}
            toast={toast}
            wallet={wallet}
          />
        </div>
      </main>
      {donationVisible && (
        <DonationDialog
          busy={state.operation.busy}
          onBroadcast={onBroadcastDonation}
          onCancel={onCancelDonation}
          onClose={() => setDonationVisible(false)}
          onSign={onSignDonation}
          toast={toast}
          wallet={wallet}
        />
      )}
      {pendingView !== null && (
        <WalletDialog
          accessibilityLabel="Leave settings?"
          onRequestClose={() => setPendingView(null)}
          role="alertdialog"
        >
          <VStack gap={2}>
            <Text as="h2" font="title2">
              Leave settings?
            </Text>
            <Text as="p" font="body">
              Your unsaved changes will be lost.
            </Text>
            <HStack flexWrap="wrap" gap={1} justifyContent="end">
              <Button onClick={() => setPendingView(null)} variant="secondary">
                Stay in settings
              </Button>
              <Button
                disabled={state.operation.busy}
                onClick={() => {
                  onSettingsDirtyChange(false);
                  selectView(pendingView);
                }}
                variant="negative"
              >
                Discard changes
              </Button>
            </HStack>
          </VStack>
        </WalletDialog>
      )}
    </div>
  );
}

function WalletView({
  checkForUpdates,
  clearWallet,
  colorScheme,
  copyText,
  onBroadcast,
  onCancelSignedTransaction,
  onOpenDonation,
  onSign,
  onResetSettings,
  onSaveSettings,
  portfolioRefresh,
  onSettingsDirtyChange,
  onSaveContact,
  onDeleteContact,
  runCctp,
  onCctpSession,
  refreshPortfolioInBackground,
  uniswap,
  selectView,
  setColorScheme,
  setState,
  state,
  toast,
  wallet,
}: {
  checkForUpdates: () => Promise<void>;
  clearWallet: () => void;
  colorScheme: ColorScheme;
  copyText: (value: string, message: string) => Promise<void>;
  onBroadcast: () => Promise<void>;
  onCancelSignedTransaction: () => Promise<void>;
  onOpenDonation: () => void;
  onSign: (draft: SendDraft) => Promise<void>;
  onResetSettings: () => Promise<WalletSession | null>;
  onSaveSettings: (
    settings: Parameters<typeof walletApi.updateWalletSettings>[0],
  ) => Promise<WalletSession | null>;
  onSettingsDirtyChange: (dirty: boolean) => void;
  portfolioRefresh: PortfolioRefreshPreference;
  onSaveContact: (contact: ContactInput) => Promise<boolean>;
  onDeleteContact: (id: string, skipConfirmation: boolean) => Promise<boolean>;
  runCctp: CctpRunner;
  onCctpSession: (session: WalletSession) => void;
  refreshPortfolioInBackground: () => Promise<void>;
  uniswap: UniswapController;
  selectView: (view: View) => void;
  setColorScheme: (scheme: ColorScheme) => void;
  setState: React.Dispatch<React.SetStateAction<AppState>>;
  state: AppState;
  toast: ToastFn;
  wallet: Extract<WalletState, { status: "unlocked" }>;
}) {
  const saveGroupAssets = useCallback(
    (groupAssetsByChain: boolean) => {
      void onSaveSettings({
        name: wallet.name,
        fiatCurrency: wallet.fiatCurrency,
        autoLockTimeoutSecs: wallet.autoLockTimeoutSecs,
        useCryptoSymbols: wallet.useCryptoSymbols,
        hideBelowUsd: wallet.hideBelowUsd,
        groupAssetsByChain,
      });
    },
    [onSaveSettings, wallet],
  );
  if (state.navigation.currentView === "send") {
    return (
      <SendView
        busy={state.operation.busy}
        onBroadcast={onBroadcast}
        onCancelSignedTransaction={onCancelSignedTransaction}
        onSign={onSign}
        setState={setState}
        state={state}
        toast={toast}
        wallet={wallet}
      />
    );
  }
  if (state.navigation.currentView === "receive") {
    return (
      <ReceiveView
        copyText={copyText}
        setState={setState}
        state={state}
        toast={toast}
        wallet={wallet}
      />
    );
  }
  if (state.navigation.currentView === "swap")
    return (
      <SwapView
        fiatCurrency={wallet.fiatCurrency}
        usdExchangeRate={wallet.usdExchangeRate}
        assets={wallet.assets}
        enabledNetworks={wallet.enabledNetworks}
        useCryptoSymbols={wallet.useCryptoSymbols}
        uniswap={uniswap}
        busy={state.operation.busy}
        run={runCctp}
        onSession={onCctpSession}
        refreshPortfolio={refreshPortfolioInBackground}
      />
    );
  if (state.navigation.currentView === "contacts")
    return (
      <ContactsView
        busy={state.operation.busy}
        contacts={wallet.contacts}
        onDelete={onDeleteContact}
        onSave={onSaveContact}
        skipDeleteConfirmation={wallet.skipContactDeleteConfirmation}
      />
    );
  if (state.navigation.currentView === "assets")
    return (
      <AssetsView
        wallet={wallet}
        collapse={wallet.groupAssetsByChain}
        onCollapse={saveGroupAssets}
      />
    );
  if (state.navigation.currentView === "activity")
    return <ActivityView copyText={copyText} setState={setState} state={state} wallet={wallet} />;
  if (state.navigation.currentView === "settings") {
    return (
      <SettingsView
        busy={state.operation.busy}
        checkForUpdates={checkForUpdates}
        clearWallet={clearWallet}
        colorScheme={colorScheme}
        onDirtyChange={onSettingsDirtyChange}
        onOpenDonation={onOpenDonation}
        onReset={onResetSettings}
        onSave={onSaveSettings}
        portfolioRefresh={portfolioRefresh}
        setColorScheme={setColorScheme}
        wallet={wallet}
      />
    );
  }
  return (
    <DashboardView
      portfolio={state.portfolio}
      selectView={selectView}
      wallet={wallet}
      collapse={wallet.groupAssetsByChain}
      onCollapse={saveGroupAssets}
    />
  );
}

function LoadingBar() {
  return (
    <Box background="bgPrimary" height="4px" position="fixed" top="0" width="100%" zIndex={10} />
  );
}

function SplashScreen() {
  return (
    <Box className="splash" padding={3}>
      <VStack alignItems="center" gap={2}>
        <img alt="VaultForge" className="logo" height={64} src={appLogoUrl} width={64} />
        <Text font="title2">Opening VaultForge</Text>
        <Text color="fgMuted" font="body">
          Loading encrypted wallet session…
        </Text>
      </VStack>
    </Box>
  );
}

const MotionSpan = m<ComponentPropsWithoutRef<"span">>("span");

function NavSelectionIndicator({ surface }: { surface: "sidebar" | "mobile" }) {
  const reducedMotion = useMediaQuery("(prefers-reduced-motion: reduce)");
  return (
    <MotionSpan
      aria-hidden="true"
      className="nav-selection-indicator"
      initial={false}
      layoutId={reducedMotion ? undefined : `wallet-selection-${surface}`}
      transition={{ layout: { duration: 0.22, ease: "easeOut" } }}
    />
  );
}

function SidebarItemContent({
  active,
  color,
  icon,
  isCollapsed,
  title,
}: {
  active?: boolean;
  color: ThemeVars.Color;
  icon: IconProps["name"];
  isCollapsed?: boolean;
  title: string;
}) {
  return (
    <HStack
      alignItems="center"
      className={
        isCollapsed ? "sidebar-item-content sidebar-item-collapsed" : "sidebar-item-content"
      }
      color={color}
      gap={isCollapsed ? 0 : 2}
      justifyContent={isCollapsed ? "center" : undefined}
      paddingX={isCollapsed ? 0 : 2}
      paddingY={isCollapsed ? 0 : 2}
    >
      {active && <NavSelectionIndicator surface="sidebar" />}
      <Icon aria-hidden="true" color={color} name={icon} />
      {!isCollapsed && (
        <Text color={color} font="headline">
          {title}
        </Text>
      )}
    </HStack>
  );
}

function PageScrollbar() {
  const isMobile = useMediaQuery("(max-width: 767px)");
  return (
    <Scrollbar
      className="main-scrollbar"
      controls={isMobile ? "wallet-document-scroll" : "wallet-main-scroll"}
      label="Scroll main content vertically"
      orientation="vertical"
      target="main"
    />
  );
}

function InfoCard({ body, title }: { body: string; title: string }) {
  return (
    <ContentCard background="bgSecondary" borderRadius={300} gap={1} padding={3}>
      <Text font="label1">{title}</Text>
      <Text color="fgMuted" font="body">
        {body}
      </Text>
    </ContentCard>
  );
}

function setupTitle(step: number, flow: "create" | "import") {
  const titles: Record<number, string> = {
    1: "Get started",
    2: flow === "import" ? "Import wallet" : "Create wallet",
    3: "Recovery phrase",
    4: "Preferences",
    5: "Confirm backup",
  };
  return titles[step] ?? "Wallet setup";
}

const setupSteps = ["Flow", "Identity", "Seed", "Settings", "Confirm"].map((label, index) => ({
  id: String(index + 1),
  label,
  accessibilityLabel: `Step ${index + 1}: ${label}`,
}));

function SetupProgress({ step }: { step: number }) {
  return (
    <Stepper
      accessibilityLabel="Wallet setup progress"
      activeStepId={String(step)}
      direction="horizontal"
      gap={0.5}
      StepperHeaderComponent={null}
      StepperLabelComponent={SetupStepLabel}
      StepperProgressComponent={null}
      steps={setupSteps}
    />
  );
}

function SetupStepLabel({ active, step, visited }: StepperLabelProps) {
  return (
    <HStack alignItems="center" aria-hidden="true" gap={1} justifyContent="center">
      <Box
        alignItems="center"
        background={active ? "bgPrimaryWash" : "bgSecondary"}
        borderRadius={400}
        display="flex"
        flexShrink={0}
        height="28px"
        justifyContent="center"
        width="28px"
      >
        <Text color={active ? "fgPrimary" : visited ? "fg" : "fgMuted"} font="label2">
          {step.id}
        </Text>
      </Box>
      <Text
        className="setup-progress-label"
        color={active || visited ? "fg" : "fgMuted"}
        font="label2"
      >
        {step.label}
      </Text>
    </HStack>
  );
}

function SetupChoice({ onChoose }: { onChoose: (flow: "create" | "import") => void }) {
  return (
    <VStack gap={2}>
      <Text color="fgMuted" font="body">
        Create new wallet or import existing BIP39 recovery phrase.
      </Text>
      <ShortcutButton
        shortcut="N"
        shortcutLabel="Create wallet"
        block
        onClick={() => onChoose("create")}
      >
        Create new wallet
      </ShortcutButton>
      <ShortcutButton
        shortcut="I"
        shortcutLabel="Import wallet"
        block
        onClick={() => onChoose("import")}
        variant="secondary"
      >
        Import existing wallet
      </ShortcutButton>
    </VStack>
  );
}

function SetupIdentity({
  updateWizard,
  wizard,
}: {
  updateWizard: (update: (current: AppState["onboarding"]) => AppState["onboarding"]) => void;
  wizard: AppState["onboarding"];
}) {
  const strength = walletPasswordStrength(wizard.walletPassword);
  const strengthColor: ThemeVars.Color =
    strength.score >= 3 ? "fgPositive" : strength.score === 2 ? "fgWarning" : "fgNegative";
  return (
    <VStack gap={2}>
      <TextInput
        label="Wallet name"
        onChange={(event) => updateWizard((current) => ({ ...current, name: event.target.value }))}
        placeholder="Primary Vault"
        value={wizard.name}
      />
      <PasswordInput
        autoComplete="new-password"
        label="Wallet password"
        minLength={8}
        onChange={(value) => updateWizard((current) => ({ ...current, walletPassword: value }))}
        placeholder="Minimum 8 characters"
        value={wizard.walletPassword}
      />
      <Box background="bgSecondary" borderRadius={300} padding={2} width="100%">
        <VStack gap={1} width="100%">
          <HStack alignItems="center" justifyContent="space-between" width="100%">
            <Text color="fgMuted" font="label2">
              Password strength:
            </Text>
            <Text color={strengthColor} font="label1">
              {strength.label}
            </Text>
          </HStack>
          <ProgressBar
            accessibilityLabel={`Password strength: ${strength.label}`}
            color={strengthColor}
            progress={strength.score / 4}
            style={{ width: "100%" }}
            weight="heavy"
          />
        </VStack>
      </Box>
      <PasswordInput
        autoComplete="new-password"
        label="Confirm wallet password"
        minLength={8}
        onChange={(value) =>
          updateWizard((current) => ({ ...current, confirmWalletPassword: value }))
        }
        value={wizard.confirmWalletPassword}
      />
    </VStack>
  );
}

function SetupRecovery({
  updateWizard,
  wizard,
}: {
  updateWizard: (update: (current: AppState["onboarding"]) => AppState["onboarding"]) => void;
  wizard: AppState["onboarding"];
}) {
  if (wizard.flow === "import") {
    const wordCount = recoveryPhraseWordCount(wizard.recoveryPhrase);
    return (
      <VStack gap={2}>
        <Text color="fgMuted" font="body">
          Enter recovery phrase exactly as backed up.
        </Text>
        <VStack gap={0.5}>
          <NativeTextArea
            accessibilityLabel="Recovery phrase"
            autoCapitalize="none"
            autoComplete="off"
            className="native-textarea"
            onChange={(event) =>
              updateWizard((current) => ({
                ...current,
                recoveryPhrase: sanitizeRecoveryPhraseInput(event.target.value),
              }))
            }
            placeholder="12, 15, 18, 21, or 24 word phrase"
            spellCheck={false}
            value={wizard.recoveryPhrase}
          />
          <Box alignSelf="flex-end">
            <AnimatedNumber
              ariaLive="polite"
              color="fgMuted"
              font="label2"
              suffix={wordCount === 1 ? " word" : " words"}
              value={wordCount}
            />
          </Box>
        </VStack>
        <Bip39PassphraseInput updateWizard={updateWizard} wizard={wizard} />
      </VStack>
    );
  }

  return (
    <VStack gap={2}>
      <Text color="fgMuted" font="body">
        Choose BIP39 recovery phrase length. Phrase generates before confirmation.
      </Text>
      <Grid columns={2} gap={2}>
        {[12, 24].map((count) => (
          <Button
            key={count}
            onClick={() =>
              updateWizard((current) => ({
                ...current,
                wordCount: count as 12 | 24,
                recoveryPhrase: current.wordCount === count ? current.recoveryPhrase : "",
                acknowledgedBackup: current.wordCount === count && current.acknowledgedBackup,
              }))
            }
            variant={wizard.wordCount === count ? "primary" : "secondary"}
          >
            {count} words
          </Button>
        ))}
      </Grid>
      <CdsSelect
        accessibilityLabel="Custom recovery phrase length"
        onChange={(value) =>
          updateWizard((current) => ({
            ...current,
            wordCount: Number(value) as 15 | 18 | 21,
            recoveryPhrase: current.wordCount === Number(value) ? current.recoveryPhrase : "",
            acknowledgedBackup: current.wordCount === Number(value) && current.acknowledgedBackup,
          }))
        }
        options={[
          { label: "15 words", value: "15" },
          { label: "18 words", value: "18" },
          { label: "21 words", value: "21" },
        ]}
        value={[15, 18, 21].includes(wizard.wordCount) ? String(wizard.wordCount) : "15"}
      />
      <Bip39PassphraseInput updateWizard={updateWizard} wizard={wizard} />
    </VStack>
  );
}

function Bip39PassphraseInput({
  updateWizard,
  wizard,
}: {
  updateWizard: (update: (current: AppState["onboarding"]) => AppState["onboarding"]) => void;
  wizard: AppState["onboarding"];
}) {
  return (
    <VStack gap={1}>
      <PasswordInput
        autoComplete="off"
        label="BIP-39 passphrase (not recommended for most users)"
        onChange={(bip39Passphrase) =>
          updateWizard((current) => ({ ...current, bip39Passphrase, acknowledgedBackup: false }))
        }
        placeholder="Optional; leave blank for a standard recovery phrase"
        value={wizard.bip39Passphrase}
      />
      <Text color="fgMuted" font="body">
        This is separate from your wallet password. Every passphrase opens a different wallet. If
        you forget it or enter it differently during recovery, your funds may be inaccessible. Back
        it up separately and enter it exactly as written.
      </Text>
    </VStack>
  );
}

function SetupPreferences({
  updateWizard,
  wizard,
}: {
  updateWizard: (update: (current: AppState["onboarding"]) => AppState["onboarding"]) => void;
  wizard: AppState["onboarding"];
}) {
  return (
    <VStack gap={3}>
      <VStack gap={1}>
        <Text font="label1">Networks</Text>
        <Grid columnMin="130px" gap={1}>
          {networks.map((network) => (
            <Checkbox
              checked={wizard.enabledNetworks.includes(network.id)}
              key={network.id}
              onChange={(event) =>
                updateWizard((current) => ({
                  ...current,
                  enabledNetworks: event.target.checked
                    ? [...new Set([...current.enabledNetworks, network.id])]
                    : current.enabledNetworks.filter((id) => id !== network.id),
                }))
              }
            >
              {network.nickname ?? network.name}
            </Checkbox>
          ))}
        </Grid>
      </VStack>
      <CdsSelect
        label="Auto-lock timeout"
        onChange={(value) =>
          updateWizard((current) => ({
            ...current,
            autoLockTimeoutSecs: value === "0" ? null : Number(value),
          }))
        }
        options={AUTO_LOCK_OPTIONS.map((option) => ({
          label: option.label,
          value: option.value,
        }))}
        value={wizard.autoLockTimeoutSecs === null ? "0" : String(wizard.autoLockTimeoutSecs)}
      />
      <CdsSelect
        label="Display currency"
        onChange={(value) =>
          updateWizard((current) => ({ ...current, fiatCurrency: value as FiatCurrency }))
        }
        options={fiatCurrencies.map((currency) => ({
          label: `${currency.label} (${currency.code})`,
          value: currency.code,
        }))}
        value={wizard.fiatCurrency}
      />
      <Switch
        checked={wizard.useCryptoSymbols}
        onChange={(event) =>
          updateWizard((current) => ({ ...current, useCryptoSymbols: event.target.checked }))
        }
      >
        Use crypto symbols where available
      </Switch>
    </VStack>
  );
}

function SetupConfirm({
  updateWizard,
  wizard,
}: {
  updateWizard: (update: (current: AppState["onboarding"]) => AppState["onboarding"]) => void;
  wizard: AppState["onboarding"];
}) {
  const [passphraseVisible, setPassphraseVisible] = useState(false);
  const visiblePhrase = wizard.recoveryPhraseVisible
    ? wizard.recoveryPhrase
    : wizard.recoveryPhrase.replace(/\S/g, "•");
  return (
    <VStack gap={2}>
      <Text color="fgMuted" font="body">
        {wizard.flow === "import"
          ? "Confirm recovery phrase before import."
          : "Write down recovery phrase before creating wallet."}
      </Text>
      <NativeTextArea
        accessibilityLabel="Recovery phrase"
        autoCapitalize="none"
        autoComplete="off"
        className="native-textarea"
        readOnly
        spellCheck={false}
        value={visiblePhrase}
      />
      <Button
        onClick={() =>
          updateWizard((current) => ({
            ...current,
            recoveryPhraseVisible: !current.recoveryPhraseVisible,
          }))
        }
        size="s"
        variant="secondary"
      >
        {wizard.recoveryPhraseVisible ? "Hide recovery phrase" : "Show recovery phrase"}
      </Button>
      {wizard.bip39Passphrase && (
        <VStack gap={1}>
          <TextInput
            autoComplete="off"
            end={
              <Button
                onClick={() => setPassphraseVisible((visible) => !visible)}
                size="s"
                transparent
                type="button"
              >
                {passphraseVisible ? "Hide passphrase" : "Show passphrase"}
              </Button>
            }
            label="BIP-39 passphrase"
            readOnly
            type={passphraseVisible ? "text" : "password"}
            value={wizard.bip39Passphrase}
          />
          <Text color="fgWarning" font="body">
            Keep it with your backup; the recovery phrase alone will open a different wallet.
          </Text>
        </VStack>
      )}
      {wizard.flow === "create" && (
        <Checkbox
          checked={wizard.acknowledgedBackup}
          onChange={(event) =>
            updateWizard((current) => ({ ...current, acknowledgedBackup: event.target.checked }))
          }
        >
          {wizard.bip39Passphrase
            ? "I backed up my recovery phrase and BIP-39 passphrase and understand both are needed to recover this wallet."
            : "I backed up my recovery phrase and understand it is needed to recover this wallet."}
        </Checkbox>
      )}
      <Text color="fgMuted" font="body">
        {wizard.wordCount} words · {wizard.enabledNetworks.length} networks ·{" "}
        {wizard.autoLockTimeoutSecs
          ? `${wizard.autoLockTimeoutSecs / 60} min auto-lock`
          : "Auto-lock off"}
      </Text>
    </VStack>
  );
}

function SetupActions({
  onBack,
  onNext,
  submitLabel,
}: {
  onBack: () => void;
  onNext: () => void;
  submitLabel: string;
}) {
  return (
    <HStack gap={2}>
      <ShortcutButton shortcut="B" shortcutLabel="Back" block onClick={onBack} variant="secondary">
        Back
      </ShortcutButton>
      <ShortcutButton shortcut="N" shortcutLabel={submitLabel} block onClick={onNext}>
        {submitLabel}
      </ShortcutButton>
    </HStack>
  );
}

function ColorSchemeToggle({
  colorScheme,
  setColorScheme,
}: {
  colorScheme: ColorScheme;
  setColorScheme: (scheme: ColorScheme) => void;
}) {
  return (
    <HStack alignItems="center" color="fg" gap={0.5}>
      <Icon aria-hidden="true" color="currentColor" name="sun" size="s" />
      <Switch
        aria-label="Dark mode"
        checked={colorScheme === "dark"}
        onChange={(event) => setColorScheme(event.target.checked ? "dark" : "light")}
      />
      <Icon aria-hidden="true" color="currentColor" name="moon" size="s" />
    </HStack>
  );
}

function TopBar({
  isOffline,
  onLock,
  onRefresh,
  selectView,
  state,
  wallet,
}: {
  isOffline: boolean;
  onLock: () => void;
  onRefresh: () => void;
  selectView: (view: View) => void;
  state: AppState;
  wallet: Extract<WalletState, { status: "unlocked" }>;
}) {
  const { hidden, toggle } = usePortfolioPrivacy();
  const privacyLabel = hidden ? "Show portfolio amounts" : "Hide portfolio amounts";
  const isCompact = useMediaQuery("(max-width: 640px)");
  const status = isOffline
    ? "No internet connection. Balances may be out of sync."
    : state.portfolio.status === "refreshing"
      ? "Updating balances…"
      : state.portfolio.status === "stale"
        ? "Portfolio data may be out of date. Refresh to retry."
        : "";
  return (
    <ContentCard
      background="bgElevation1"
      borderRadius={400}
      className="topbar"
      gap={2}
      padding={3}
    >
      <HStack alignItems="center" flexWrap="wrap" gap={2} justifyContent="space-between">
        <VStack gap={0.5}>
          <Text as="h1" font="title1">
            {wallet.name}
          </Text>
          {status && (
            <HStack alignItems="center" color="fgMuted" gap={1}>
              {isOffline && <Icon aria-hidden="true" color="currentColor" name="noWifi" size="s" />}
              <Text color="currentColor" font="body" role="status">
                {status}
              </Text>
            </HStack>
          )}
        </VStack>
        <HStack className="topbar-actions" flexWrap="wrap" gap={1}>
          <Tooltip content={privacyLabel}>
            <IconButton
              accessibilityLabel={privacyLabel}
              height="40px"
              minWidth="40px"
              name={hidden ? "invisible" : "visible"}
              onClick={toggle}
              size="s"
              variant={hidden ? "primary" : "secondary"}
            />
          </Tooltip>
          <ShortcutButton
            shortcut="F"
            shortcutLabel="Refresh portfolio"
            accessibilityLabel="Refresh portfolio"
            borderRadius={isCompact ? 1000 : undefined}
            disabled={state.portfolio.status === "refreshing"}
            height={isCompact ? "40px" : undefined}
            onClick={onRefresh}
            padding={isCompact ? 0 : undefined}
            size="s"
            start={
              isCompact ? undefined : (
                <Icon aria-hidden="true" color="currentColor" name="refresh" size="s" />
              )
            }
            variant="secondary"
            width={isCompact ? "40px" : undefined}
          >
            {isCompact ? (
              <Box as="span" alignItems="center" display="flex" justifyContent="center">
                <Icon aria-hidden="true" color="currentColor" name="refresh" size="s" />
              </Box>
            ) : (
              "Refresh"
            )}
          </ShortcutButton>
          <ShortcutButton
            shortcut="L"
            shortcutLabel="Lock wallet"
            accessibilityLabel="Lock wallet"
            borderRadius={isCompact ? 1000 : undefined}
            height={isCompact ? "40px" : undefined}
            onClick={onLock}
            padding={isCompact ? 0 : undefined}
            size="s"
            start={
              isCompact ? undefined : (
                <Icon aria-hidden="true" color="currentColor" name="lock" size="s" />
              )
            }
            variant="secondary"
            width={isCompact ? "40px" : undefined}
          >
            {isCompact ? (
              <Box as="span" alignItems="center" display="flex" justifyContent="center">
                <Icon aria-hidden="true" color="currentColor" name="lock" size="s" />
              </Box>
            ) : (
              "Lock"
            )}
          </ShortcutButton>
          <ShortcutButton
            shortcut="S"
            shortcutLabel="Send funds"
            accessibilityLabel="Send funds"
            onClick={() => selectView("send")}
            size="s"
            start={<Icon aria-hidden="true" color="currentColor" name="paperAirplane" size="s" />}
          >
            <span className="topbar-send-label">Send funds</span>
            <span className="topbar-send-label-short">Send</span>
          </ShortcutButton>
        </HStack>
      </HStack>
    </ContentCard>
  );
}

function AddressList({
  copyText,
  wallet,
}: {
  copyText: (value: string, message: string) => Promise<void>;
  wallet: Extract<WalletState, { status: "unlocked" }>;
}) {
  const addresses = new Set<string>();
  const items = wallet.enabledNetworks.flatMap((id) => {
    const network = networkById(id);
    if (!network) return [];
    const address = addressForNetwork(wallet, network);
    if (!address || addresses.has(network.addressKey)) return [];
    addresses.add(network.addressKey);
    return [
      {
        address,
        network: network.addressKey === "evm" ? "ethereum" : network.id,
        label: network.addressKey === "evm" ? "EVM" : network.name,
      },
    ];
  });
  return (
    <Box borderedTop className="address-list" paddingTop={2} width="100%">
      <VStack gap={1} minWidth="0" width="100%">
        <Text color="fgMuted" font="label2">
          Addresses
        </Text>
        {items.map((item) => (
          <HStack
            alignItems="center"
            className="address-row"
            gap={1}
            justifyContent="space-between"
            key={item.label}
          >
            <Text className="address-text" mono>
              <span className="address-label">{item.label}:</span>
              <ExplorerLink network={item.network} value={item.address} type="address">
                <SidebarAddress address={item.address} />
              </ExplorerLink>
            </Text>
            <Button
              accessibilityLabel={`Copy ${item.label} address`}
              borderRadius={1000}
              className="icon-button"
              height="36px"
              minWidth="36px"
              onClick={() => void copyText(item.address, "Address copied.")}
              padding={0}
              size="s"
              variant="secondary"
            >
              <Icon aria-hidden="true" color="currentColor" name="copy" size="s" />
            </Button>
          </HStack>
        ))}
      </VStack>
    </Box>
  );
}

function formatUsdCutoff(value: number) {
  return `$${Number.isInteger(value) ? value : value.toFixed(2)}`;
}

function HiddenAssetsNote({ cutoff }: { cutoff: number }) {
  const formatted = formatUsdCutoff(cutoff);
  return (
    <HStack alignItems="center" color="fgMuted" gap={1}>
      <Text color="currentColor" font="label1">
        Why am I not seeing all my assets?
      </Text>
      <Tooltip
        content={`Assets worth less than ${formatted} in your portfolio are hidden. You can change this at any time in settings.`}
      >
        <Icon color="currentColor" name="info" size="s" tabIndex={0} />
      </Tooltip>
    </HStack>
  );
}

function DashboardView({
  collapse,
  onCollapse,
  portfolio,
  selectView,
  wallet,
}: {
  selectView: (view: View) => void;
  collapse: boolean;
  onCollapse: (value: boolean) => void;
  portfolio: AppState["portfolio"];
  wallet: Extract<WalletState, { status: "unlocked" }>;
}) {
  const { hidden } = usePortfolioPrivacy();
  const assets = assetGroups(wallet.assets, collapse, wallet.hideBelowUsd);
  const gasWarnings = lowGasWarnings(wallet.assets);
  const totalUsd = assets.reduce((sum, group) => sum + group.valueUsd, 0);
  const change = portfolioChange(wallet.assets);
  return (
    <Grid className="dashboard-grid" gap={3}>
      <VStack gap={3}>
        <ContentCard background="bgElevation1" borderRadius={400} gap={3} padding={4}>
          <HStack alignItems="start" flexWrap="wrap" gap={3} justifyContent="space-between">
            <VStack gap={0.5}>
              <Text as="h2" font="title1">
                Portfolio
              </Text>
              {portfolio.lastBalanceRefreshAt !== null && (
                <RelativeTime
                  font="caption"
                  prefix="Balances updated "
                  timestamp={new Date(portfolio.lastBalanceRefreshAt).toISOString()}
                />
              )}
              {portfolio.balanceRefreshFailures.length > 0 && (
                <Text color="fgMuted" font="caption" textTransform="none">
                  Balance refresh failed for {portfolio.balanceRefreshFailures.join(", ")}.
                </Text>
              )}
            </VStack>
            <VStack alignItems="end" gap={0.5}>
              <Text color="fgMuted" font="label2">
                Total value
              </Text>
              {hidden ? (
                <>
                  <Text font="title1">
                    <PortfolioAmount />
                  </Text>
                  <Text color="fgMuted" font="label1">
                    <PortfolioAmount /> 24h
                  </Text>
                </>
              ) : (
                <>
                  <AnimatedNumber
                    font="title1"
                    format={moneyFormatOptions(wallet.fiatCurrency)}
                    key={wallet.fiatCurrency}
                    value={usdToFiat(totalUsd, wallet.usdExchangeRate)}
                  />
                  <AnimatedNumber
                    color={change >= 0 ? "fgPositive" : "fgNegative"}
                    font="label1"
                    format={{
                      style: "percent",
                      signDisplay: "always",
                      minimumFractionDigits: 2,
                      maximumFractionDigits: 2,
                    }}
                    suffix=" 24h"
                    value={change / 100}
                  />
                </>
              )}
            </VStack>
          </HStack>
          <Switch checked={collapse} onChange={(event) => onCollapse(event.target.checked)}>
            Group across chains
          </Switch>
          <HiddenAssetsNote cutoff={wallet.hideBelowUsd} />
          {assets.length > 0 ? (
            <HorizontalScrollArea label="Scroll portfolio assets horizontally" wheelScroll>
              <HStack gap={2}>
                {assets.map((asset) => (
                  <AssetCard
                    gasWarnings={gasWarnings}
                    group={asset}
                    key={asset.id}
                    wallet={wallet}
                  />
                ))}
              </HStack>
            </HorizontalScrollArea>
          ) : (
            <EmptyState
              body="Unlock or refresh wallet to load provider balances."
              title="No assets"
            />
          )}
        </ContentCard>
        <PortfolioAllocation
          fiatCurrency={wallet.fiatCurrency}
          groups={assets}
          usdExchangeRate={wallet.usdExchangeRate}
          useCryptoSymbols={wallet.useCryptoSymbols}
        />
        <ContentCard background="bgElevation1" borderRadius={400} gap={2} padding={3}>
          <HStack className="dashboard-activity-header" justifyContent="space-between">
            <Text as="h2" font="title2">
              Recent activity
            </Text>
            <ShortcutButton
              shortcut="H"
              shortcutLabel="View activity"
              onClick={() => selectView("activity")}
              size="s"
              transparent
            >
              View all
            </ShortcutButton>
          </HStack>
          <VStack gap={1}>
            {wallet.activity.slice(0, 5).map((item) => (
              <ActivityRow item={item} key={item.id} />
            ))}
            {wallet.activity.length === 0 && (
              <EmptyState
                body="Signed sends, swaps, and wallet events appear here."
                title="No recent activity"
              />
            )}
          </VStack>
        </ContentCard>
      </VStack>
      <ContentCard
        alignSelf="start"
        background="bgElevation1"
        borderRadius={400}
        className="quick-actions"
        gap={2}
        padding={3}
      >
        <Text as="h2" font="title2">
          Quick actions
        </Text>
        <ShortcutButton shortcut="S" shortcutLabel="Send" block onClick={() => selectView("send")}>
          Send
        </ShortcutButton>
        <ShortcutButton
          shortcut="R"
          shortcutLabel="Receive"
          block
          onClick={() => selectView("receive")}
          variant="secondary"
        >
          Receive
        </ShortcutButton>
        <ShortcutButton
          shortcut="W"
          shortcutLabel="Swap"
          block
          onClick={() => selectView("swap")}
          variant="secondary"
        >
          Swap
        </ShortcutButton>
      </ContentCard>
    </Grid>
  );
}

function SendView({
  busy,
  onBroadcast,
  onCancelSignedTransaction,
  onSign,
  setState,
  state,
  toast,
  wallet,
}: {
  busy: boolean;
  onBroadcast: () => Promise<void>;
  onCancelSignedTransaction: () => Promise<void>;
  onSign: (draft: SendDraft) => Promise<void>;
  setState: React.Dispatch<React.SetStateAction<AppState>>;
  state: AppState;
  toast: ToastFn;
  wallet: Extract<WalletState, { status: "unlocked" }>;
}) {
  if (state.send.signedTransaction) {
    return (
      <SignedTransactionView
        busy={busy}
        onBroadcast={onBroadcast}
        onCancel={onCancelSignedTransaction}
        signed={state.send.signedTransaction}
        wallet={wallet}
      />
    );
  }
  return (
    <SendForm
      busy={busy}
      draft={state.send.draft}
      onDraftChange={(draft) =>
        setState((current) => ({ ...current, send: { ...current.send, draft } }))
      }
      onSign={onSign}
      toast={toast}
      wallet={wallet}
    />
  );
}

function SendForm({
  busy,
  disabled = false,
  draft,
  embedded = false,
  enabledNetworkIds,
  onDraftChange,
  onSign,
  recipient,
  toast,
  wallet,
}: {
  busy: boolean;
  disabled?: boolean;
  draft: SendDraft;
  embedded?: boolean;
  enabledNetworkIds?: readonly NetworkId[];
  onDraftChange: (draft: SendDraft) => void;
  onSign: (draft: SendDraft) => Promise<unknown>;
  recipient?: string;
  toast: ToastFn;
  wallet: Extract<WalletState, { status: "unlocked" }>;
}) {
  const networkIds = enabledNetworkIds ?? wallet.enabledNetworks;
  const selectedAssetId = assetKey(draft);
  const [maxLoading, setMaxLoading] = useState(false);
  const maxRequestRef = useRef(0);
  const draftRef = useRef(draft);
  draftRef.current = draft;
  useEffect(() => {
    maxRequestRef.current += 1;
    setMaxLoading(false);
  }, [draft.network, selectedAssetId]);
  const gasWarning = lowGasWarnings(wallet.assets).get(draft.network);
  const availableNetworks = sortNetworksForSelection(networkIds, wallet.assets);
  const availableAssets = sortAssetsForSelection(
    wallet.assets.filter((asset) => asset.network === draft.network),
  );
  const hasSelectedAsset = !!findAsset(availableAssets, draft);
  const bitcoinAmountSatsValid =
    draft.network === "bitcoin" && !draft.token_address && !!draft.amount.trim();
  let bitcoinAmountSats: string | null = null;
  if (bitcoinAmountSatsValid) {
    const asset = findAsset(availableAssets, draft);
    if (asset) {
      try {
        bitcoinAmountSats = toWei(draft.amount, asset.decimals);
      } catch {
        bitcoinAmountSats = null;
      }
    }
  }
  const selectedSendAsset = findAsset(availableAssets, draft);
  let enteredBaseUnits = "0";
  if (selectedSendAsset && draft.amount.trim()) {
    try {
      enteredBaseUnits = toWei(draft.amount, selectedSendAsset.decimals);
    } catch {
      enteredBaseUnits = "";
    }
  }
  const feeRecipient =
    recipient !== undefined ? (isDonationAddressPlaceholder(recipient) ? "" : recipient) : draft.to;
  const bitcoinPreview = useUtxoPreview(
    draft.network === "bitcoin" && !draft.token_address ? (bitcoinAmountSats ?? "0") : null,
    (amount) => walletApi.previewBitcoinSend({ amount }),
  );
  const transferFee = useTransferFeeEstimate({
    amount: enteredBaseUnits,
    network: draft.network,
    tokenAddress: draft.token_address,
    to: feeRecipient,
  });
  const nativeFeeAsset = wallet.assets.find(
    (asset) => asset.network === draft.network && asset.token_address === null,
  );
  const maxDisabled = !hasSelectedAsset || maxLoading;
  const updateDraft = (update: (current: SendDraft) => SendDraft) => {
    onDraftChange(update(draft));
  };
  const applyMaxAmount = async () => {
    const asset = findAsset(availableAssets, draft);
    if (!asset) return;
    const requestId = ++maxRequestRef.current;
    const targetKey = assetKey(asset);
    setMaxLoading(true);
    try {
      const nextAmount = await resolveMaxAmount({
        asset,
        resolveNativeMax: async () => {
          if (asset.network === "bitcoin") {
            const cached = bitcoinPreview.preview?.maxSendSats;
            if (cached && cached !== "0") return cached;
          }
          return walletApi.previewMaxTransfer({
            network: asset.network,
            to: feeRecipient,
          });
        },
      });
      if (
        nextAmount !== null &&
        maxRequestRef.current === requestId &&
        assetKey(draftRef.current) === targetKey
      ) {
        onDraftChange({ ...draftRef.current, amount: nextAmount });
      }
    } catch (error) {
      if (maxRequestRef.current === requestId) toast(formatError(error), "error");
    } finally {
      if (maxRequestRef.current === requestId) setMaxLoading(false);
    }
  };
  const submit: SubmitEventHandler<HTMLFormElement> = (event) => {
    event.preventDefault();
    if (disabled || !hasSelectedAsset || !networkIds.includes(draft.network)) return;
    void onSign(recipient ? { ...draft, to: recipient } : draft);
  };
  const form = (
    <form onSubmit={submit}>
      <VStack gap={2}>
        <NetworkSelect
          label="Network"
          networks={availableNetworks}
          onChange={(networkId) =>
            updateDraft((current) => sendDraftForNetwork(current, networkId, wallet.assets))
          }
          value={draft.network}
        />
        {gasWarning && (
          <Banner
            color="fgWarning"
            showDismiss={false}
            startIcon="warning"
            startIconColor="currentColor"
            variant="warning"
          >
            <Text color="currentColor" font="label2">
              {gasWarning}
            </Text>
          </Banner>
        )}
        <Grid
          gap={2}
          templateColumns="minmax(0, 1fr) minmax(0, min(220px, calc((100% - var(--space-2)) / 2)))"
          width="100%"
        >
          <Box minWidth={0} width="100%">
            <AssetSelect
              assets={availableAssets}
              label="Asset"
              onChange={(asset) =>
                updateDraft((current) => ({
                  ...current,
                  symbol: asset.symbol,
                  network: asset.network,
                  token_address: asset.token_address ?? null,
                  amount: assetKey(current) === assetKey(asset) ? current.amount : "",
                  utxoAuto: true,
                  utxoCount: null,
                }))
              }
              useCryptoSymbols={wallet.useCryptoSymbols}
              value={hasSelectedAsset ? selectedAssetId : ""}
            />
          </Box>
          <Box minWidth={0} width="100%">
            <AmountMaxField
              asset={selectedSendAsset}
              baseUnits={enteredBaseUnits}
              currency={wallet.fiatCurrency}
              label={
                draft.network === "solana" && draft.token_address ? "Amount to debit" : "Amount"
              }
              maxDisabled={maxDisabled}
              maxLoading={maxLoading}
              onChange={(value) => updateDraft((current) => ({ ...current, amount: value }))}
              onMax={() => void applyMaxAmount()}
              rate={wallet.usdExchangeRate}
              required
              value={draft.amount}
            />
          </Box>
        </Grid>
        <AssetBalanceNote asset={selectedSendAsset} useCryptoSymbols={wallet.useCryptoSymbols} />
        <NativeMaxReserveNote asset={selectedSendAsset} />
        {draft.network !== "bitcoin" && !transferFee.preview && transferFee.loading && (
          <Text color="fgMuted" font="caption" textTransform="none">
            Estimating network fee…
          </Text>
        )}
        {draft.network !== "bitcoin" && transferFee.preview && nativeFeeAsset && (
          <Text color="fgMuted" font="caption" textTransform="none">
            Network fee estimate:{" "}
            {formatWei(
              transferFee.preview.feeAmount,
              transferFee.preview.decimals,
              transferFee.preview.decimals,
            )}{" "}
            {displayAssetSymbol(nativeFeeAsset, wallet)}
            {feeFiatSuffix(transferFee.preview.feeAmount, nativeFeeAsset, wallet)}
          </Text>
        )}
        {draft.network === "solana" && draft.token_address && (
          <Text color="fgMuted" font="body">
            Token transfer fees are included in this amount. Review the recipient’s net amount
            before broadcast.
          </Text>
        )}
        {availableAssets.length === 0 && (
          <Text color="fgMuted" font="body">
            No assets are available on this network.
          </Text>
        )}
        {recipient ? (
          <VStack gap={1}>
            <Text color="fgMuted" font="label2">
              Donation address
            </Text>
            <Text font="body" style={{ wordBreak: "break-all" }}>
              {recipient}
            </Text>
          </VStack>
        ) : (
          <RecipientField
            contacts={wallet.contacts}
            network={draft.network}
            onChange={(value) => updateDraft((current) => ({ ...current, to: value }))}
            placeholder={sendAddressPlaceholder(draft.network)}
            value={draft.to}
          />
        )}
        {draft.network === "bitcoin" &&
          !draft.token_address &&
          selectedSendAsset &&
          bitcoinAmountSats &&
          bitcoinAmountSats !== "0" && (
            <UtxoPicker
              auto={draft.utxoAuto}
              count={draft.utxoCount}
              error={bitcoinPreview.error}
              feeDecimals={selectedSendAsset.decimals}
              feeFiat={(fee) =>
                swapFiatValue(fee, selectedSendAsset, wallet.fiatCurrency, wallet.usdExchangeRate)
              }
              feeSymbol={displayAssetSymbol(selectedSendAsset, wallet)}
              loading={bitcoinPreview.loading}
              onChange={(utxoAuto, utxoCount) =>
                updateDraft((current) => ({ ...current, utxoAuto, utxoCount }))
              }
              preview={bitcoinPreview.preview}
              title="Bitcoin UTXOs"
            />
          )}
        {draft.network === "xrpl" && (
          <TextInput
            label="Destination tag"
            max="4294967295"
            min="0"
            onChange={(event) =>
              updateDraft((current) => ({
                ...current,
                destinationTag: event.target.value === "" ? null : Number(event.target.value),
              }))
            }
            placeholder="Required by some exchanges"
            step="1"
            type="number"
            value={draft.destinationTag ?? ""}
          />
        )}
        <TextInput
          label="Note"
          onChange={(event) => updateDraft((current) => ({ ...current, note: event.target.value }))}
          placeholder="Optional transaction memo"
          value={draft.note}
        />
        <HStack alignItems="center" gap={2}>
          <TokenTaxWarning
            labels={
              selectedSendAsset
                ? transferTaxLabels(
                    selectedSendAsset,
                    enteredBaseUnits || null,
                    displayAssetSymbol(selectedSendAsset, wallet),
                  )
                : []
            }
          />
          <Button disabled={disabled || !hasSelectedAsset} loading={busy} type="submit">
            Sign transaction
          </Button>
        </HStack>
      </VStack>
    </form>
  );
  if (embedded) return form;
  return (
    <ContentCard background="bgElevation1" borderRadius={400} gap={3} maxWidth="760px" padding={4}>
      <VStack gap={1}>
        <Text color="fgMuted" font="label2">
          Transfer
        </Text>
        <Text as="h2" font="title1">
          Send crypto
        </Text>
        <Text color="fgMuted" font="body">
          Transactions are signed locally before broadcast. Review signed details before confirming
          the transaction.
        </Text>
      </VStack>
      {form}
    </ContentCard>
  );
}

function SignedTransactionView({
  busy,
  onCancel,
  onBroadcast,
  signed,
  wallet,
}: {
  busy: boolean;
  onCancel: () => Promise<void>;
  onBroadcast: () => Promise<void>;
  signed: SignedTransaction;
  wallet: Extract<WalletState, { status: "unlocked" }>;
}) {
  const { hidden } = usePortfolioPrivacy();
  const feeDecimals = networkById(signed.network)?.nativeAsset.decimals ?? signed.decimals;
  const feeAsset = wallet.assets.find(
    (asset) => asset.network === signed.network && asset.token_address === null,
  );
  const feeFiat = feeAsset
    ? swapFiatValue(signed.feeAmount, feeAsset, wallet.fiatCurrency, wallet.usdExchangeRate)
    : "";
  const signedAsset = findAsset(wallet.assets, {
    network: signed.network,
    token_address: signed.tokenAddress,
  });
  const signedFeeSchedule = signed.solanaTokenSend?.feeSchedule;
  const signedTaxAsset = signedFeeSchedule
    ? {
        ...(signedAsset ?? {
          network: signed.network,
          token_address: signed.tokenAddress,
          solana_token: null,
          symbol: signed.symbol,
          name: signed.symbol,
          balance: signed.amount,
          decimals: signed.decimals,
          price_usd: 0,
          change_24h: 0,
        }),
        transfer_tax: {
          basisPoints: signedFeeSchedule.basisPoints,
          maximumFee: signedFeeSchedule.maximumFee,
        },
      }
    : signedAsset;
  return (
    <ContentCard background="bgElevation1" borderRadius={400} gap={3} maxWidth="960px" padding={4}>
      <VStack gap={1}>
        <Text color="fgPrimary" font="label2">
          Signed transfer
        </Text>
        <Text as="h2" font="title1">
          Review signature
        </Text>
        <Text color="fgMuted" font="body">
          Broadcast only if each detail matches intent.
        </Text>
      </VStack>
      <Grid columnMin="240px" gap={2}>
        <Detail label="From" value={shortAddress(signed.from)} />
        <Detail label="To" value={shortAddress(signed.to)} />
        {signed.destinationTag !== null && signed.destinationTag !== undefined && (
          <Detail label="Destination tag" value={String(signed.destinationTag)} />
        )}
        <Detail
          label={signed.solanaTokenSend ? "Token amount debited" : "Amount"}
          value={`${formatWei(signed.amount, signed.decimals, signed.solanaTokenSend ? signed.decimals : 6)} ${displaySymbolForSigned(signed, wallet)}`}
        />
        {solanaTokenSendDetails(signed, displaySymbolForSigned(signed, wallet)).map((detail) => (
          <Detail key={detail.label} label={detail.label} value={detail.value} />
        ))}
        <Detail
          label="Network fee"
          value={`${formatWei(signed.feeAmount, feeDecimals)} ${signed.feeSymbol}${
            feeFiat && feeFiat !== "Price unavailable" ? ` · ${feeFiat}` : ""
          }`}
        />
        <Detail
          label="Total debit"
          value={`${formatWei(signed.totalDebit, signed.decimals, signed.solanaTokenSend ? signed.decimals : 6)} ${displaySymbolForSigned(signed, wallet)}`}
        />
        <Detail
          label="Post-send balance"
          value={`${hidden ? hiddenAmount : formatWei(signed.postBalance, signed.decimals, signed.solanaTokenSend ? signed.decimals : 6)} ${displaySymbolForSigned(signed, wallet)}`}
        />
        <Detail
          label="Estimated value"
          value={money(usdToFiat(signed.fiatValue, wallet.usdExchangeRate), wallet.fiatCurrency)}
        />
        <Detail label="Network" value={networkDisplayName(signed.network)} />
        <Detail label={transactionReferenceLabel(signed.network)} value={signed.nonce} />
        <Detail label="Signed" value={new Date(signed.signedAt).toLocaleString()} />
      </Grid>
      <Detail label="Payload hash" mono value={signed.payloadHash} />
      <Detail label="Signature" mono value={signed.signature} />
      <HStack alignItems="center" flexWrap="wrap" gap={2}>
        <TokenTaxWarning
          labels={transferTaxLabels(
            signedTaxAsset,
            signed.amount,
            displaySymbolForSigned(signed, wallet),
          )}
        />
        <Button loading={busy} onClick={() => void onBroadcast()}>
          Broadcast signed transaction
        </Button>
        <ShortcutButton
          loading={busy}
          onClick={() => void onCancel()}
          shortcut="B"
          shortcutLabel="Cancel signed transaction"
          variant="secondary"
        >
          Edit transaction
        </ShortcutButton>
      </HStack>
    </ContentCard>
  );
}

function ReceiveView({
  copyText,
  setState,
  state,
  toast,
  wallet,
}: {
  copyText: (value: string, message: string) => Promise<void>;
  setState: React.Dispatch<React.SetStateAction<AppState>>;
  state: AppState;
  toast: ToastFn;
  wallet: Extract<WalletState, { status: "unlocked" }>;
}) {
  const availableNetworks = wallet.enabledNetworks.flatMap((id) => {
    const network = networkById(id);
    return network ? [network] : [];
  });
  const network =
    availableNetworks.find((item) => item.id === state.receive.networkId) ?? availableNetworks[0];
  const address = network ? addressForNetwork(wallet, network) : "";
  const payload = network ? receivePayload(wallet, network) : "";
  const qrSvg = useQrSvg(payload, state.receive.qrResilience, toast);

  if (!network)
    return (
      <EmptyState
        body="Enable a network during setup before receiving funds."
        title="No receive network"
      />
    );

  const download = () => {
    if (!qrSvg || !address) return;
    const blob = new Blob([qrSvg], { type: "image/svg+xml;charset=utf-8" });
    const url = URL.createObjectURL(blob);
    const link = document.createElement("a");
    link.href = url;
    link.download = `vaultforge-${network.id}-${shortAddress(address).replace(/[^a-zA-Z0-9]/g, "")}-qr.svg`;
    document.body.appendChild(link);
    link.click();
    link.remove();
    URL.revokeObjectURL(url);
    toast("QR code downloaded.", "success");
  };

  return (
    <ContentCard background="bgElevation1" borderRadius={400} gap={3} maxWidth="760px" padding={4}>
      <VStack gap={1}>
        <Text color="fgMuted" font="label2">
          Receive
        </Text>
        <Text as="h2" font="title1">
          Deposit address
        </Text>
      </VStack>
      <Grid
        className="receive-grid"
        gap={2}
        templateColumns="minmax(0, min(220px, calc((100% - var(--space-2)) / 2))) minmax(0, 1fr)"
      >
        <CdsSelect
          className="receive-select"
          label="Receive network"
          searchable
          onChange={(value) =>
            setState((current) => ({
              ...current,
              receive: { ...current.receive, networkId: value as NetworkId },
            }))
          }
          options={availableNetworks.map((item) => ({
            label: `${item.name} - ${networkLabel(item, wallet.useCryptoSymbols)}`,
            icon: chainIconPath(item.id),
            value: item.id,
          }))}
          style={{ width: "100%" }}
          value={network.id}
        />
        <CdsSelect
          className="receive-select"
          label="QR resilience"
          onChange={(value) =>
            setState((current) => ({
              ...current,
              receive: { ...current.receive, qrResilience: value as QrResilience },
            }))
          }
          options={QR_RESILIENCE_OPTIONS}
          style={{ width: "100%" }}
          value={state.receive.qrResilience}
        />
      </Grid>
      <VStack alignItems="center" background="bgPrimaryWash" borderRadius={300} gap={2} padding={3}>
        <Box
          alignItems="center"
          background="bg"
          borderRadius={200}
          className="qr"
          display="flex"
          height="224px"
          justifyContent="center"
          width="224px"
        >
          {payload && qrSvg ? (
            <img
              alt="QR code for the receiving address"
              src={`data:image/svg+xml;charset=utf-8,${encodeURIComponent(qrSvg)}`}
            />
          ) : (
            <Text color="fgMuted" font="body">
              {payload ? "Generating QR…" : "Receive not available for this network."}
            </Text>
          )}
        </Box>
        <HStack flexWrap="wrap" gap={1} justifyContent="center">
          <ShortcutButton
            shortcut="J"
            shortcutLabel="Copy SVG"
            disabled={!qrSvg}
            onClick={() => qrSvg && void copyText(qrSvg, "QR SVG copied.")}
            size="s"
            start={<Icon aria-hidden="true" color="currentColor" name="copy" size="s" />}
            variant="secondary"
          >
            Copy SVG
          </ShortcutButton>
          <ShortcutButton
            shortcut="G"
            shortcutLabel="Download SVG"
            disabled={!qrSvg}
            onClick={download}
            size="s"
            start={<Icon aria-hidden="true" color="currentColor" name="download" size="s" />}
            variant="secondary"
          >
            Download SVG
          </ShortcutButton>
        </HStack>
        <VStack gap={0.5} width="100%">
          <Text font="label1">{network.name} receive payload</Text>
          <Text mono overflow="break">
            {payload || "No address derived for this network."}
          </Text>
          <Text mono overflow="break">
            {address || ""}
          </Text>
        </VStack>
        <ShortcutButton
          shortcut="K"
          shortcutLabel="Copy address"
          disabled={!address}
          onClick={() => void copyText(address, "Receive address copied.")}
        >
          Copy address
        </ShortcutButton>
      </VStack>
    </ContentCard>
  );
}

function AssetsView({
  wallet,
  collapse,
  onCollapse,
}: {
  wallet: Extract<WalletState, { status: "unlocked" }>;
  collapse: boolean;
  onCollapse: (value: boolean) => void;
}) {
  const [selectedChains, setSelectedChains] = useState<NetworkId[]>([]);
  const [currentPage, setCurrentPage] = useState(1);
  const [pageSize, setPageSize] = useState(12);
  const availableNetworks = networks.filter((network) =>
    wallet.assets.some((asset) => asset.network === network.id),
  );
  const filteredAssets =
    selectedChains.length === 0
      ? wallet.assets
      : wallet.assets.filter((asset) => selectedChains.includes(asset.network));
  const assets = assetGroups(filteredAssets, collapse, wallet.hideBelowUsd);
  const gasWarnings = lowGasWarnings(wallet.assets);
  const totalPages = Math.max(1, Math.ceil(assets.length / pageSize));
  const visiblePage = Math.min(currentPage, totalPages);
  const pageStart = (visiblePage - 1) * pageSize;
  const visibleAssets = assets.slice(pageStart, pageStart + pageSize);
  const firstAssetIndex = assets.length === 0 ? 0 : pageStart + 1;
  const lastAssetIndex = Math.min(pageStart + pageSize, assets.length);

  return (
    <ContentCard background="bgElevation1" borderRadius={400} gap={3} padding={4}>
      <HStack alignItems="center" justifyContent="space-between">
        <Text as="h2" font="title1">
          Assets
        </Text>
        <HStack alignItems="center" gap={2}>
          <Text color="fgMuted" font="body">
            {assets.length} tracked
          </Text>
          <PopoverPanel
            accessibilityLabel="Filter assets by chain"
            content={
              <ScrollArea
                label="Scroll chain filter vertically"
                maxHeight="400px"
                scrollbarPlacement="inset"
              >
                <VStack padding={2}>
                  <ControlGroup<"all" | NetworkId, CheckboxProps<"all" | NetworkId>>
                    ControlComponent={Checkbox}
                    direction="vertical"
                    gap={1}
                    label="Filter assets by chain"
                    onChange={(event) => {
                      const { checked, value } = event.target;
                      if (value === "all") {
                        setSelectedChains([]);
                        setCurrentPage(1);
                        return;
                      }
                      const networkId = value as NetworkId;
                      setSelectedChains((current) =>
                        checked
                          ? current.includes(networkId)
                            ? current
                            : [...current, networkId]
                          : current.filter((id) => id !== networkId),
                      );
                      setCurrentPage(1);
                    }}
                    options={[
                      { value: "all", children: "All chains" },
                      ...availableNetworks.map((network) => ({
                        value: network.id,
                        children: (
                          <HStack alignItems="center" gap={1}>
                            <img
                              alt=""
                              className="asset-chain-filter-icon"
                              src={chainIconPath(network.id)}
                            />
                            <Text font="body">{network.name}</Text>
                          </HStack>
                        ),
                      })),
                    ]}
                    role="group"
                    value={selectedChains.length === 0 ? ["all"] : selectedChains}
                  />
                </VStack>
              </ScrollArea>
            }
            contentPosition={{ placement: "bottom-end" }}
            minPanelWidth="240px"
            maxPanelHeight="400px"
            styles={{ content: { overflow: "hidden" } }}
          >
            <ShortcutButton
              shortcut="O"
              shortcutLabel="Filter assets"
              size="s"
              startIcon="filter"
              variant="secondary"
            >
              Filter
            </ShortcutButton>
          </PopoverPanel>
        </HStack>
      </HStack>
      <Switch
        checked={collapse}
        onChange={(event) => {
          onCollapse(event.target.checked);
          setCurrentPage(1);
        }}
      >
        Group across chains
      </Switch>
      <HiddenAssetsNote cutoff={wallet.hideBelowUsd} />
      <Grid className="assets-grid" columnMin="280px" gap={2}>
        {visibleAssets.map((asset) => (
          <AssetCard gasWarnings={gasWarnings} group={asset} key={asset.id} wallet={wallet} />
        ))}
        {assets.length === 0 && (
          <EmptyState
            body="Unlock or refresh wallet to view provider balances."
            title="No assets tracked"
          />
        )}
      </Grid>
      {assets.length > 0 && (
        <HStack
          alignItems="center"
          className="assets-pagination"
          flexWrap="wrap"
          gap={2}
          justifyContent="space-between"
        >
          <HStack alignItems="center" flexWrap="wrap" gap={2}>
            <Text color="fgMuted" font="body">
              Assets per page
            </Text>
            <CdsSelect
              accessibilityLabel="Assets per page"
              className="assets-page-size-select"
              onChange={(value) => {
                setPageSize(Number(value));
                setCurrentPage(1);
              }}
              options={[
                { label: "12", value: "12" },
                { label: "24", value: "24" },
                { label: "48", value: "48" },
              ]}
              value={String(pageSize)}
            />
            <Text color="fgMuted" font="body">
              Showing {firstAssetIndex}–{lastAssetIndex} of {assets.length}
            </Text>
          </HStack>
          {totalPages > 1 && (
            <Pagination
              accessibilityLabel="Asset pages"
              activePage={visiblePage}
              onChange={setCurrentPage}
              totalPages={totalPages}
            />
          )}
        </HStack>
      )}
    </ContentCard>
  );
}

function ActivityView({
  copyText,
  setState,
  state,
  wallet,
}: {
  copyText: (value: string, message: string) => Promise<void>;
  setState: React.Dispatch<React.SetStateAction<AppState>>;
  state: AppState;
  wallet: Extract<WalletState, { status: "unlocked" }>;
}) {
  const selected = selectedActivity(wallet, state.navigation.selectedActivityId);
  return (
    <Grid className="activity-grid" gap={3}>
      <ContentCard background="bgElevation1" borderRadius={400} gap={2} padding={3}>
        <Text as="h2" font="title1">
          Activity
        </Text>
        <VStack gap={1}>
          {wallet.activity.map((item) => (
            <ActivityRow
              active={selected?.id === item.id}
              item={item}
              key={item.id}
              onClick={() =>
                setState((current) => ({
                  ...current,
                  navigation: { ...current.navigation, selectedActivityId: item.id },
                }))
              }
            />
          ))}
          {wallet.activity.length === 0 && (
            <EmptyState
              body="Signed sends, swaps, and wallet changes appear here."
              title="No activity yet"
            />
          )}
        </VStack>
      </ContentCard>
      <ActivityDetails copyText={copyText} item={selected} />
    </Grid>
  );
}

function DonationDialog({
  busy,
  onBroadcast,
  onCancel,
  onClose,
  onSign,
  toast,
  wallet,
}: {
  busy: boolean;
  onBroadcast: (signed: SignedTransaction) => Promise<boolean>;
  onCancel: (signed: SignedTransaction) => Promise<boolean>;
  onClose: () => void;
  onSign: (draft: SendDraft) => Promise<SignedTransaction | null>;
  toast: ToastFn;
  wallet: Extract<WalletState, { status: "unlocked" }>;
}) {
  const networkIds = donationNetworkIds(wallet.enabledNetworks);
  const availableNetworks = sortNetworksForSelection(networkIds, wallet.assets);
  const [draft, setDraft] = useState<SendDraft>(() => {
    const network = availableNetworks[0]?.id;
    return network ? donationDraftForNetwork(network, wallet.assets) : emptySendDraft();
  });
  const [signed, setSigned] = useState<SignedTransaction | null>(null);
  const recipient = donationRecipientForNetwork(draft.network);
  const placeholder = recipient ? isDonationAddressPlaceholder(recipient.address) : false;

  const updateDraft = (next: SendDraft) => {
    const nextRecipient = donationRecipientForNetwork(next.network);
    if (!nextRecipient) {
      setDraft(next);
      return;
    }
    const networkChanged = next.network !== draft.network;
    setDraft({
      ...next,
      to: nextRecipient.address,
      destinationTag: networkChanged ? (nextRecipient.destinationTag ?? null) : next.destinationTag,
      note: networkChanged ? (nextRecipient.note ?? "") : next.note,
    });
  };

  const close = async () => {
    if (signed) {
      const canceled = await onCancel(signed);
      if (!canceled) return;
      setSigned(null);
    }
    onClose();
  };

  const broadcast = async () => {
    if (!signed) return;
    const success = await onBroadcast(signed);
    if (success) {
      setSigned(null);
      onClose();
    }
  };

  return (
    <WalletDialog
      accessibilityLabel="Donate crypto"
      maxWidth="520px"
      onRequestClose={() => void close()}
      width="100%"
    >
      <VStack flexGrow={1} gap={3} minHeight={0} width="100%">
        <HStack alignItems="flex-start" flexShrink={0} gap={2} justifyContent="space-between">
          <VStack gap={0.5}>
            <HStack alignItems="center" gap={0.75}>
              <Icon
                aria-hidden="true"
                name="heart"
                size="xs"
                style={{ color: "rgb(var(--pink60))" }}
              />
              <Text color="fgMuted" font="label2">
                Support VaultForge
              </Text>
            </HStack>
            <Text as="h2" font="title1">
              Donate crypto
            </Text>
            <Text color="fgMuted" font="body">
              Choose a network and asset.
            </Text>
          </VStack>
          <IconButton
            accessibilityLabel="Close donation dialog"
            name="close"
            onClick={() => void close()}
            size="s"
            transparent
          />
        </HStack>
        <ScrollArea flex label="Scroll donation dialog vertically" scrollbarPlacement="gutter">
          {signed ? (
            <SignedTransactionView
              busy={busy}
              onBroadcast={broadcast}
              onCancel={close}
              signed={signed}
              wallet={wallet}
            />
          ) : availableNetworks.length === 0 ? (
            <Text color="fgMuted" font="body">
              Enable a network to donate on-chain.
            </Text>
          ) : (
            <VStack gap={2}>
              {placeholder && (
                <Banner
                  color="fgWarning"
                  showDismiss={false}
                  startIcon="warning"
                  startIconColor="currentColor"
                  variant="warning"
                >
                  <Text color="currentColor" font="label2">
                    Donation addresses are placeholders. Replace them in src/donations.ts before
                    sending.
                  </Text>
                </Banner>
              )}
              <SendForm
                busy={busy}
                disabled={placeholder}
                draft={draft}
                embedded
                enabledNetworkIds={networkIds}
                onDraftChange={updateDraft}
                onSign={async (nextDraft) => {
                  const nextSigned = await onSign(nextDraft);
                  if (nextSigned) setSigned(nextSigned);
                }}
                recipient={recipient?.address}
                toast={toast}
                wallet={wallet}
              />
            </VStack>
          )}
        </ScrollArea>
      </VStack>
    </WalletDialog>
  );
}

function SettingsView({
  busy,
  checkForUpdates,
  clearWallet,
  colorScheme,
  onDirtyChange,
  onOpenDonation,
  onReset,
  onSave,
  portfolioRefresh,
  setColorScheme,
  wallet,
}: {
  busy: boolean;
  checkForUpdates: () => Promise<void>;
  clearWallet: () => void;
  colorScheme: ColorScheme;
  onDirtyChange: (dirty: boolean) => void;
  onOpenDonation: () => void;
  onReset: () => Promise<WalletSession | null>;
  onSave: (
    settings: Parameters<typeof walletApi.updateWalletSettings>[0],
  ) => Promise<WalletSession | null>;
  portfolioRefresh: PortfolioRefreshPreference;
  setColorScheme: (scheme: ColorScheme) => void;
  wallet: Extract<WalletState, { status: "unlocked" }>;
}) {
  const [name, setName] = useState(wallet.name);
  const [fiatCurrency, setFiatCurrency] = useState(wallet.fiatCurrency);
  const [autoLockTimeoutSecs, setAutoLockTimeoutSecs] = useState(wallet.autoLockTimeoutSecs);
  const [useCryptoSymbols, setUseCryptoSymbols] = useState(wallet.useCryptoSymbols);
  const [hideBelowUsd, setHideBelowUsd] = useState(String(wallet.hideBelowUsd));
  const [groupAssetsByChain, setGroupAssetsByChain] = useState(wallet.groupAssetsByChain);
  const [refreshMinutes, setRefreshMinutes] = useState(portfolioRefresh.minutes);
  const [credentialsDirty, setCredentialsDirty] = useState(false);
  const hideBelowParsed = Number(hideBelowUsd);
  const hideBelowValid =
    hideBelowUsd.trim() !== "" && Number.isFinite(hideBelowParsed) && hideBelowParsed >= 0;
  const dirty =
    name !== wallet.name ||
    fiatCurrency !== wallet.fiatCurrency ||
    autoLockTimeoutSecs !== wallet.autoLockTimeoutSecs ||
    useCryptoSymbols !== wallet.useCryptoSymbols ||
    !hideBelowValid ||
    hideBelowParsed !== wallet.hideBelowUsd ||
    groupAssetsByChain !== wallet.groupAssetsByChain ||
    refreshMinutes !== portfolioRefresh.minutes ||
    credentialsDirty;
  const atDefaults =
    name === wallet.name &&
    fiatCurrency === DEFAULT_WALLET_SETTINGS.fiatCurrency &&
    autoLockTimeoutSecs === DEFAULT_WALLET_SETTINGS.autoLockTimeoutSecs &&
    useCryptoSymbols === DEFAULT_WALLET_SETTINGS.useCryptoSymbols &&
    hideBelowValid &&
    hideBelowParsed === DEFAULT_WALLET_SETTINGS.hideBelowUsd &&
    groupAssetsByChain === DEFAULT_WALLET_SETTINGS.groupAssetsByChain &&
    refreshMinutes === DEFAULT_PORTFOLIO_REFRESH_MINUTES &&
    colorScheme === DEFAULT_COLOR_SCHEME;
  useLayoutEffect(() => onDirtyChange(dirty), [dirty, onDirtyChange]);

  const submit: SubmitEventHandler<HTMLFormElement> = async (event) => {
    event.preventDefault();
    if (!hideBelowValid) return;
    const session = await onSave({
      name,
      fiatCurrency,
      autoLockTimeoutSecs,
      useCryptoSymbols,
      hideBelowUsd: hideBelowParsed,
      groupAssetsByChain,
    });
    if (session && refreshMinutes !== portfolioRefresh.minutes) {
      portfolioRefresh.save(refreshMinutes);
    }
    if (session?.wallet_name != null) {
      const savedName = session.wallet_name;
      setName((current) => (current === name ? savedName : current));
    }
  };
  const resetDefaults = async () => {
    const session = await onReset();
    if (!session || session.locked || !session.has_wallet) return;
    portfolioRefresh.save(DEFAULT_PORTFOLIO_REFRESH_MINUTES);
    setColorScheme(DEFAULT_COLOR_SCHEME);
    setName(session.wallet_name ?? wallet.name);
    setFiatCurrency(session.fiat_currency ?? DEFAULT_WALLET_SETTINGS.fiatCurrency);
    setAutoLockTimeoutSecs(
      session.auto_lock_timeout_secs ?? DEFAULT_WALLET_SETTINGS.autoLockTimeoutSecs,
    );
    setUseCryptoSymbols(session.use_crypto_symbols ?? DEFAULT_WALLET_SETTINGS.useCryptoSymbols);
    setHideBelowUsd(String(session.hide_below_usd ?? DEFAULT_WALLET_SETTINGS.hideBelowUsd));
    setGroupAssetsByChain(
      session.group_assets_by_chain ?? DEFAULT_WALLET_SETTINGS.groupAssetsByChain,
    );
    setRefreshMinutes(DEFAULT_PORTFOLIO_REFRESH_MINUTES);
  };
  return (
    <ContentCard background="bgElevation1" borderRadius={400} gap={3} maxWidth="760px" padding={4}>
      <HStack alignItems="flex-start" gap={1} justifyContent="space-between">
        <VStack gap={1}>
          <Text color="fgMuted" font="label2">
            Preferences
          </Text>
          <Text as="h2" font="title1">
            Wallet settings
          </Text>
        </VStack>
        <ColorSchemeToggle colorScheme={colorScheme} setColorScheme={setColorScheme} />
      </HStack>
      <form onSubmit={(event) => void submit(event)}>
        <VStack gap={3}>
          <TextInput
            label="Wallet name"
            maxLength={48}
            onChange={(event) => setName(event.target.value)}
            required
            value={name}
          />
          <CdsSelect
            label="Auto-lock timeout"
            onChange={(value) => setAutoLockTimeoutSecs(value === "0" ? null : Number(value))}
            options={AUTO_LOCK_OPTIONS.map((option) => ({
              label: option.label,
              value: option.value,
            }))}
            value={autoLockTimeoutSecs === null ? "0" : String(autoLockTimeoutSecs)}
          />
          <CdsSelect
            label="Balance auto-refresh"
            onChange={(value) => {
              const option = PORTFOLIO_REFRESH_OPTIONS.find((option) => option.value === value);
              if (option) setRefreshMinutes(option.value);
            }}
            options={PORTFOLIO_REFRESH_OPTIONS}
            value={refreshMinutes}
          />
          <CdsSelect
            label="Display currency"
            onChange={(value) => setFiatCurrency(value as FiatCurrency)}
            options={fiatCurrencies.map((currency) => ({
              label: `${currency.label} (${currency.code})`,
              value: currency.code,
            }))}
            value={fiatCurrency}
          />
          <TextInput
            label="Hide assets worth less than (USD)"
            inputMode="decimal"
            onChange={(event) => setHideBelowUsd(event.target.value)}
            value={hideBelowUsd}
          />
          <Switch
            checked={useCryptoSymbols}
            onChange={(event) => setUseCryptoSymbols(event.target.checked)}
          >
            Use crypto symbols where available
          </Switch>
          <Switch
            checked={groupAssetsByChain}
            onChange={(event) => setGroupAssetsByChain(event.target.checked)}
          >
            Group assets across chains
          </Switch>
          <HStack flexWrap="wrap" gap={2}>
            <ShortcutButton
              shortcut="V"
              shortcutLabel="Save settings"
              disabled={!hideBelowValid}
              loading={busy}
              type="submit"
            >
              Save settings
            </ShortcutButton>
            <Button
              disabled={busy || atDefaults}
              onClick={() => void resetDefaults()}
              type="button"
              variant="secondary"
            >
              Reset to defaults
            </Button>
          </HStack>
        </VStack>
      </form>
      <ProviderCredentials onDirtyChange={setCredentialsDirty} />
      <Box borderedTop paddingTop={3} width="100%">
        <HStack
          alignItems="center"
          flexWrap="wrap"
          gap={2}
          justifyContent="space-between"
          width="100%"
        >
          <VStack gap={0.5}>
            <Text font="label1">Application updates</Text>
            <HStack alignItems="center" flexWrap="wrap" gap={1}>
              <Text color="fgMuted" font="body">
                Installed version: v{appVersion}
              </Text>
              <VersionInformation />
            </HStack>
          </VStack>
          <ShortcutButton
            shortcut="U"
            shortcutLabel="Check for updates"
            onClick={() => void checkForUpdates()}
            size="s"
            style={{ marginLeft: "auto" }}
            variant="secondary"
          >
            Check for updates
          </ShortcutButton>
        </HStack>
      </Box>
      <Box borderedTop paddingTop={3} width="100%">
        <HStack
          alignItems="center"
          flexWrap="wrap"
          gap={2}
          justifyContent="space-between"
          width="100%"
        >
          <VStack gap={0.5}>
            <Text font="label1">Support VaultForge</Text>
            <Text color="fgMuted" font="body">
              Donate crypto on any enabled network.
            </Text>
          </VStack>
          <Button
            className="donation-button"
            onClick={onOpenDonation}
            size="s"
            style={{
              background: "rgb(var(--pink60))",
              color: "rgb(var(--gray0))",
              marginLeft: "auto",
            }}
            type="button"
            variant="primary"
          >
            <HStack alignItems="center" gap={1} justifyContent="center">
              <Icon aria-hidden="true" color="currentColor" name="heart" size="s" />
              <span>Donate</span>
            </HStack>
          </Button>
        </HStack>
      </Box>
      <Box background="bgNegativeWash" borderRadius={300} padding={3}>
        <VStack gap={1}>
          <Text color="fgNegative" font="label1">
            Danger zone
          </Text>
          <Text color="fgMuted" font="body">
            Remove encrypted local wallet file only after recovery phrase backup verification.
          </Text>
          <Button onClick={clearWallet} variant="negative">
            Clear local wallet
          </Button>
        </VStack>
      </Box>
    </ContentCard>
  );
}

function DeleteWalletDialog({
  setState,
  state,
}: {
  setState: React.Dispatch<React.SetStateAction<AppState>>;
  state: AppState;
}) {
  const dialog = state.dialogs.deleteWallet;
  const [backupConfirmed, setBackupConfirmed] = useState(false);
  useEffect(() => {
    if (dialog.step !== "confirm") setBackupConfirmed(false);
  }, [dialog.step]);
  if (dialog.step === "idle") return null;
  const cancel = () =>
    setState((current) => ({
      ...current,
      dialogs: { ...current.dialogs, deleteWallet: { step: "idle", secondsRemaining: 10 } },
    }));
  if (dialog.step === "countdown" || dialog.step === "deleting") {
    const deleting = dialog.step === "deleting";
    return (
      <Modal
        accessibilityLabel={deleting ? "Deleting wallet" : "Wallet deletion countdown"}
        background="bgElevation2"
        borderRadius={400}
        disableOverlayPress
        onRequestClose={() => {
          if (!deleting) cancel();
        }}
        padding={4}
        role="alertdialog"
        shouldCloseOnEscPress={!deleting}
        visible
      >
        <VStack alignItems="center" gap={2}>
          {deleting && (
            <Text color="fgNegative" font="label2">
              Deletion in progress
            </Text>
          )}
          <Text as="h2" font="title1">
            {deleting ? "Deleting..." : "Deleting wallet files in"}
          </Text>
          {deleting ? (
            <Text aria-live="polite" color="fgMuted" font="body" role="status">
              Removing the stored wallet and clearing wallet data. Please wait.
            </Text>
          ) : (
            <>
              <Text color="fgNegative" font="display2">
                {dialog.secondsRemaining}
              </Text>
              <ShortcutButton
                block
                onClick={cancel}
                shortcut="B"
                shortcutLabel="Cancel deletion"
                variant="secondary"
              >
                Cancel
              </ShortcutButton>
            </>
          )}
        </VStack>
      </Modal>
    );
  }
  return (
    <Modal
      accessibilityLabel="Delete stored wallet"
      background="bgElevation2"
      borderRadius={400}
      disableOverlayPress
      onRequestClose={cancel}
      padding={4}
      role="alertdialog"
      visible
    >
      <VStack gap={2}>
        <Text color="fgNegative" font="label2">
          Destructive action
        </Text>
        <Text as="h2" font="title1">
          Delete stored wallet?
        </Text>
        <Text color="fgMuted" font="body">
          You can lose all funds if your recovery phrase is not backed up and stored in a safe
          location.
        </Text>
        <Checkbox
          checked={backupConfirmed}
          onChange={(event) => setBackupConfirmed(event.target.checked)}
        >
          I have backed up my recovery phrase
        </Checkbox>
        <HStack gap={2}>
          <ShortcutButton
            block
            onClick={cancel}
            shortcut="B"
            shortcutLabel="Cancel deletion"
            variant="secondary"
          >
            Cancel
          </ShortcutButton>
          <Button
            block
            disabled={!backupConfirmed}
            onClick={() => {
              if (!backupConfirmed) return;
              setState((current) => ({
                ...current,
                dialogs: {
                  ...current.dialogs,
                  deleteWallet: { step: "countdown", secondsRemaining: 10 },
                },
              }));
            }}
            variant="negative"
          >
            Continue
          </Button>
        </HStack>
      </VStack>
    </Modal>
  );
}

function AssetCard({
  gasWarnings,
  group,
  wallet,
}: {
  gasWarnings: ReadonlyMap<NetworkId, string>;
  group: AssetGroup;
  wallet: Extract<WalletState, { status: "unlocked" }>;
}) {
  const { hidden } = usePortfolioPrivacy();
  const asset = group.asset;
  const chains = assetGroupChains(group);
  const grouped = chains.length > 1;
  const chainWarnings = chains.flatMap(({ asset }) => gasWarnings.get(asset.network) ?? []);
  const gasWarning = chainWarnings.join(" ");
  const valueUsd = group.valueUsd;
  const totalUsd = wallet.assets.reduce((sum, item) => sum + assetValueUsd(item), 0);
  const allocation = totalUsd ? (valueUsd / totalUsd) * 100 : 0;
  const card = (
    <ContentCard
      background="bgSecondary"
      borderRadius={300}
      tabIndex={grouped || gasWarning ? 0 : undefined}
      className="asset-card"
      gap={2}
      minWidth="0"
      padding={3}
    >
      <HStack alignItems="start" justifyContent="space-between">
        <HStack alignItems="center" gap={2} style={{ flex: 1, minWidth: 0 }}>
          <span aria-hidden="true" className="asset-card-icon">
            <img
              alt=""
              className="asset-card-coin-icon"
              src={assetIconPath(asset)}
              onError={(event) => {
                const image = event.currentTarget;
                if (image.getAttribute("src") !== UNKNOWN_ASSET_ICON)
                  image.src = UNKNOWN_ASSET_ICON;
              }}
            />
            {!grouped && (
              <img
                alt=""
                className="asset-card-chain-icon"
                src={chainIconPath(asset.network)}
                onError={(event) => {
                  const image = event.currentTarget;
                  if (image.getAttribute("src") !== UNKNOWN_ASSET_ICON)
                    image.src = UNKNOWN_ASSET_ICON;
                }}
              />
            )}
          </span>
          <Text font="title3" overflow="truncate" style={{ minWidth: 0 }}>
            {displayAssetSymbol(asset, wallet)}
          </Text>
        </HStack>
        <HStack alignItems="center" gap={1} flexShrink={0}>
          <Text
            color={hidden ? "fgMuted" : asset.change_24h >= 0 ? "fgPositive" : "fgNegative"}
            font="label2"
            style={{ flexShrink: 0, whiteSpace: "nowrap" }}
          >
            <PortfolioAmount>
              {asset.change_24h >= 0 ? "+" : ""}
              {asset.change_24h.toFixed(2)}%
            </PortfolioAmount>
          </Text>
          {gasWarning && (
            <Icon accessibilityLabel={gasWarning} color="fgWarning" name="warning" size="s" />
          )}
        </HStack>
      </HStack>
      <Text color="fgMuted" font="body" overflow="truncate" style={{ width: "100%" }}>
        {asset.name} on{" "}
        {grouped
          ? `${chains.length} ${chains.length === 1 ? "chain" : "chains"}`
          : networkDisplayName(asset.network)}
      </Text>
      <Text font="title2">
        <PortfolioAmount>
          {money(usdToFiat(valueUsd, wallet.usdExchangeRate), wallet.fiatCurrency)}
        </PortfolioAmount>
      </Text>
      <Text color="fgMuted" font="body">
        <PortfolioAmount>{formatWei(asset.balance, asset.decimals)}</PortfolioAmount>{" "}
        {displayAssetSymbol(asset, wallet)}
      </Text>
      <VStack gap={0.5}>
        <HStack justifyContent="space-between">
          <Text color="fgMuted" font="label2">
            Allocation
          </Text>
          <Text color="fgMuted" font="label2">
            <PortfolioAmount>{allocation.toFixed(1)}%</PortfolioAmount>
          </Text>
        </HStack>
        <Box background="bgTertiary" borderRadius={400} height="8px" overflow="hidden">
          {!hidden && (
            <Box
              background="bgPrimary"
              borderRadius={400}
              height="100%"
              style={{ width: `${Math.max(2, allocation).toFixed(1)}%` }}
            />
          )}
        </Box>
      </VStack>
    </ContentCard>
  );
  return (
    <div className="asset-card-slot">
      {grouped ? (
        <Tooltip
          content={
            <ScrollArea
              label="Scroll asset chain breakdown vertically"
              maxHeight="320px"
              minWidth="220px"
              scrollbarPlacement="inset"
            >
              <VStack gap={1}>
                {chains.map((chain) => (
                  <ContentCard
                    key={chain.id}
                    background="bgSecondary"
                    borderRadius={200}
                    padding={2}
                  >
                    <HStack alignItems="center" gap={2}>
                      <VStack gap={0.25}>
                        <HStack alignItems="center" gap={1}>
                          <SelectionIcon src={chainIconPath(chain.asset.network)} />
                          <Text font="label2">{networkDisplayName(chain.asset.network)}</Text>
                        </HStack>
                        {gasWarnings.has(chain.asset.network) && (
                          <Text color="fgWarning" font="label2">
                            {gasWarnings.get(chain.asset.network)}
                          </Text>
                        )}
                        <Text font="body">
                          <PortfolioAmount>
                            {formatWei(chain.asset.balance, chain.asset.decimals)}
                          </PortfolioAmount>{" "}
                          {displayAssetSymbol(chain.asset, wallet)}
                        </Text>
                        <Text font="title3">
                          <PortfolioAmount>
                            {money(
                              usdToFiat(chain.valueUsd, wallet.usdExchangeRate),
                              wallet.fiatCurrency,
                            )}
                          </PortfolioAmount>
                        </Text>
                      </VStack>
                    </HStack>
                  </ContentCard>
                ))}
              </VStack>
            </ScrollArea>
          }
        >
          {card}
        </Tooltip>
      ) : gasWarning ? (
        <Tooltip content={gasWarning}>{card}</Tooltip>
      ) : (
        card
      )}
    </div>
  );
}

const activityIcons = new Map<string, IconProps["name"]>([
  ["cctp", "sendReceive"],
  ["receive", "arrowDown"],
  ["send", "arrowUp"],
  ["swap", "sendReceive"],
]);

const walletActivityKinds = new Set(["import", "system", "wallet_created", "wallet_imported"]);

function isTransactionActivity(item: Activity): boolean {
  return ["send", "receive", "swap", "cctp"].includes(item.kind);
}

function ActivityRow({
  active = false,
  item,
  onClick,
}: {
  active?: boolean;
  item: Activity;
  onClick?: () => void;
}) {
  const transaction = isTransactionActivity(item);

  return (
    <ListCell
      background="bgPrimaryWash"
      borderRadius={200}
      descriptionNode={<RelativeTime timestamp={item.timestamp} />}
      disableSelectionAccessory
      end={
        transaction && (
          <VStack alignItems="end" gap={0.25}>
            {item.amount && (
              <Text font="label2" mono>
                {item.amount}
              </Text>
            )}
            {item.status && (
              <Text color="fgMuted" font="label2">
                {item.status}
              </Text>
            )}
          </VStack>
        )
      }
      innerSpacing={{ paddingX: 2, paddingY: 1.5 }}
      media={
        <Box background="bgSecondary" borderRadius={200} color="fg" padding={1}>
          {walletActivityKinds.has(item.kind) ? (
            <Icon aria-hidden="true" color="fg" name="wallet" />
          ) : (
            <CdsIcon
              active={active}
              aria-hidden="true"
              color="currentColor"
              name={activityIcons.get(item.kind) ?? "activity"}
              size="m"
            />
          )}
        </Box>
      }
      onClick={onClick}
      selected={active}
      spacingVariant="condensed"
      title={item.title}
    />
  );
}

function ActivityDetails({
  copyText,
  item,
}: {
  copyText: (value: string, message: string) => Promise<void>;
  item: Activity | null;
}) {
  if (!item)
    return (
      <EmptyState body="Select an activity to inspect details." title="No activity selected" />
    );
  const transaction = isTransactionActivity(item);
  const details = transaction
    ? [
        { label: "Status", value: item.status },
        { label: "Amount", value: item.amount },
        { label: "Fee", value: item.fee },
        { label: "Network", value: item.network && networkDisplayName(item.network) },
      ]
    : (item.event_details ?? []);
  const sourceNetwork =
    item.kind === "cctp"
      ? (item.asset?.network ?? "")
      : (item.asset?.network ?? item.network ?? "");
  const destinationNetwork =
    item.kind === "cctp" ? (item.counter_asset?.network ?? "") : sourceNetwork;
  const copyableDetails: {
    label: string;
    value?: string | null;
    explorer?: { network: string; type: "tx" | "address" };
  }[] = [
    {
      label: "Transaction hash",
      value: item.hash,
      explorer: { network: item.network ?? "", type: "tx" },
    },
    { label: "From", value: item.from, explorer: { network: sourceNetwork, type: "address" } },
    { label: "To", value: item.to, explorer: { network: destinationNetwork, type: "address" } },
    { label: "Payload hash", value: item.payload_hash },
    { label: "Signature", value: item.signature },
  ];
  return (
    <ContentCard alignSelf="start" background="bgElevation1" borderRadius={400} gap={2} padding={3}>
      <Text color="fgMuted" font="label2">
        Activity details
      </Text>
      <Text as="h2" font="title2">
        {item.title}
      </Text>
      {item.subtitle && (
        <Text color="fgMuted" font="body">
          {item.subtitle}
        </Text>
      )}
      <VStack borderedTop gap={2} paddingTop={2}>
        <Detail boxed={false} label="Timestamp" value={new Date(item.timestamp).toLocaleString()} />
        {details.map(({ label, value }, index) =>
          value ? (
            <Detail boxed={false} key={`${label}:${index}`} label={label} value={value} />
          ) : null,
        )}
        {transaction &&
          copyableDetails.map(({ label, value, explorer }) =>
            value ? (
              <Detail
                boxed={false}
                copyText={copyText}
                key={label}
                label={label}
                mono
                value={value}
                explorer={explorer}
              />
            ) : null,
          )}
      </VStack>
    </ContentCard>
  );
}

function Detail({
  boxed = true,
  copyText,
  explorer,
  label,
  mono = false,
  value,
}: {
  boxed?: boolean;
  copyText?: (value: string, message: string) => Promise<void>;
  explorer?: { network: string; type: "tx" | "address" };
  label: string;
  mono?: boolean;
  value: string;
}) {
  return (
    <Box background={boxed ? "bgSecondary" : undefined} borderRadius={200} padding={boxed ? 2 : 0}>
      <HStack alignItems="start" gap={1} justifyContent="space-between">
        <VStack gap={0.5} minWidth="0">
          <Text color="fgMuted" font="label2">
            {label}
          </Text>
          <Text mono={mono} overflow="break">
            {explorer ? (
              <ExplorerLink network={explorer.network} value={value} type={explorer.type} />
            ) : (
              value
            )}
          </Text>
        </VStack>
        {copyText && (
          <Button
            accessibilityLabel={`Copy ${label}`}
            borderRadius={1000}
            className="icon-button"
            height="36px"
            minWidth="36px"
            onClick={() => void copyText(value, `${label} copied.`)}
            padding={0}
            size="s"
            variant="secondary"
          >
            <Icon aria-hidden="true" color="currentColor" name="copy" size="s" />
          </Button>
        )}
      </HStack>
    </Box>
  );
}

function EmptyState({ body, title }: { body: string; title: string }) {
  return (
    <Box background="bgSecondaryWash" borderRadius={300} padding={3} textAlign="center">
      <VStack gap={1}>
        <Text font="label1">{title}</Text>
        <Text color="fgMuted" font="body">
          {body}
        </Text>
      </VStack>
    </Box>
  );
}

function useQrSvg(payload: string, resilience: QrResilience, toast: ToastFn): string {
  const [svg, setSvg] = useState("");
  useEffect(() => {
    let active = true;
    setSvg("");
    if (!payload)
      return () => {
        active = false;
      };
    void QRCode.toString(payload, {
      color: { dark: "#111827", light: "#ffffff" },
      errorCorrectionLevel: resilience,
      margin: 2,
      type: "svg",
    })
      .then((nextSvg) => {
        if (active) setSvg(nextSvg);
      })
      .catch((error: unknown) => {
        if (active) toast(formatError(error), "error");
      });
    return () => {
      active = false;
    };
  }, [payload, resilience, toast]);
  return svg;
}

function assetValueUsd(asset: Asset) {
  return weiToNumber(asset.balance, asset.decimals) * asset.price_usd;
}

function portfolioChange(assets: Asset[]) {
  const total = assets.reduce((sum, asset) => sum + assetValueUsd(asset), 0);
  if (!total) return 0;
  return assets.reduce((sum, asset) => sum + asset.change_24h * (assetValueUsd(asset) / total), 0);
}

function displayAssetSymbol(asset: Asset, wallet: Extract<WalletState, { status: "unlocked" }>) {
  return cryptoDisplaySymbol(asset.symbol, asset.unicode_symbol, wallet.useCryptoSymbols);
}

/** Display-only fiat suffix for a native fee amount. */
function feeFiatSuffix(
  fee: string,
  asset: Asset | undefined,
  wallet: Extract<WalletState, { status: "unlocked" }>,
) {
  if (!asset) return "";
  const fiat = swapFiatValue(fee, asset, wallet.fiatCurrency, wallet.usdExchangeRate);
  return fiat === "Price unavailable" ? "" : ` · ${fiat}`;
}

function displaySymbolForSigned(
  signed: SignedTransaction,
  wallet: Extract<WalletState, { status: "unlocked" }>,
) {
  const asset = findAsset(wallet.assets, {
    network: signed.network,
    token_address: signed.tokenAddress,
  });
  return cryptoDisplaySymbol(signed.symbol, asset?.unicode_symbol, wallet.useCryptoSymbols);
}

function transactionReferenceLabel(network: NetworkId) {
  if (network === "bitcoin") return "Transaction model";
  if (network === "solana") return "Recent blockhash";
  if (network === "tron") return "Resource model";
  if (network === "xrpl") return "Sequence";
  return "Nonce";
}

function successMessage(command: SessionCommand) {
  const messages: Record<SessionCommand, string> = {
    create_wallet: "Wallet created. Recovery phrase was generated in Rust backend.",
    import_wallet: "Wallet imported successfully.",
    unlock_wallet: "Wallet unlocked.",
    update_wallet_settings: "Wallet settings updated.",
    reset_wallet_settings: "Wallet settings reset to defaults.",
    send_transaction: "Signed transaction broadcast to RPC provider.",
    swap_tokens: "Swaps are not implemented. No funds were moved.",
    clear_wallet: "Local wallet cleared.",
    refresh_portfolio: "Portfolio refreshed.",
    save_contact: "Contact saved.",
    delete_contact: "Contact deleted.",
  };
  return messages[command];
}

function refreshWarningMessage({ kind, subject }: RefreshWarning) {
  return kind === "balance"
    ? `${subject} balance refresh failed. Try again for accurate balance.`
    : `${subject} refresh failed. Try again for accurate value.`;
}
