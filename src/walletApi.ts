import { invoke } from "@tauri-apps/api/core";

import type {
  AssetIdentity,
  BitcoinSendPreview,
  CctpAttestationProgress,
  CctpPreparedStep,
  CctpState,
  ContactInput,
  FiatCurrency,
  NetworkId,
  SignedTransaction,
  TransferFeePreview,
  TxStatus,
  UniswapComparison,
  UniswapPreparedStep,
  UniswapState,
  WalletRefreshResult,
  WalletSession,
} from "./types";

export type GumStep = {
  kind: string;
  label?: string;
  status: string;
  spender?: string;
  to?: string;
};

export type GumOrder = {
  id: string;
  steps?: GumStep[];
  /** Later steps can only be simulated once earlier ones confirm. */
  deferred?: boolean;
  /** Signing can go on from the next unsigned step. */
  resumable?: boolean;
  refunded?: { amount: string; decimals: number; symbol?: string } | null;
  routeFee?: { amount: string; symbol: string; decimals: number } | null;
  route: { name: string };
  sender: string;
  recipient: string;
  amountIn: string;
  amountOut: string;
  minAmountOut: string;
  expiresAt: number;
  deposit?: { address: string };
  verified?: boolean;
  verification?: string;
  quotedSlippageBps: number;
  quotedFeeUsd?: string;
  networkFee: TransferFeePreview;
  status: string;
  detail?: string;
  sourceTx?: string;
  destinationTx?: string;
  refundTx?: string;
};

export type GumRoute = {
  id?: string;
  depositMode: boolean;
  route: { id: string; name: string };
  amountIn: string;
  amountOut: string;
  minAmountOut: string;
  expiresAt: number;
  slippageBps: number;
  etaSeconds?: number;
  sourceGasUsd?: string;
  warning?: string;
};

export const walletApi = {
  gumRecent: () => invoke<string[]>("gum_recent"),
  gumOrder: (quoteId: string) => invoke<GumOrder>("gum_order", { quoteId }),
  gumExecute: (id: string) => invoke<WalletSession>("gum_execute", { id }),
  gumStatus: (id: string) => invoke<GumOrder>("gum_status", { id }),
  gumRoutes: (
    network: NetworkId,
    destination: NetworkId,
    from: { chain: string; token: string },
    to: { chain: string; token: string },
    amount: string,
    slippageBps: number,
  ) =>
    invoke<GumRoute[]>("gum_routes", {
      request: { network, destination, from, to, amount, slippageBps },
    }),
  hasUniswapApiKey: () => invoke<boolean>("has_uniswap_api_key"),
  setUniswapApiKey: (key: string | null) => invoke<void>("set_uniswap_api_key", { key }),
  getWallet: () => invoke<WalletSession>("get_wallet"),
  refreshPortfolio: () => invoke<WalletRefreshResult>("refresh_portfolio"),
  generateMnemonic: (wordCount?: number) =>
    invoke<string>("generate_mnemonic_cmd", { wordCount: wordCount ?? null }),
  createWallet: (args: {
    name: string;
    walletPassword: string;
    fiatCurrency: FiatCurrency;
    enabledNetworks: string[];
    autoLockTimeoutSecs: number | null;
    useCryptoSymbols: boolean;
    mnemonic?: string;
    bip39Passphrase: string;
  }) => invoke<WalletRefreshResult>("create_wallet", args),
  importWallet: (args: {
    name?: string;
    mnemonic: string;
    bip39Passphrase: string;
    walletPassword: string;
    fiatCurrency: FiatCurrency;
    enabledNetworks: string[];
    autoLockTimeoutSecs: number | null;
    useCryptoSymbols: boolean;
  }) => invoke<WalletRefreshResult>("import_wallet", args),
  unlockWallet: (args: { walletPassword: string }) =>
    invoke<WalletRefreshResult>("unlock_wallet", args),
  lockWallet: () => invoke<null>("lock_wallet"),
  clearWallet: () => invoke<WalletSession>("clear_wallet"),
  saveContact: (args: ContactInput) =>
    invoke<WalletSession>("save_contact", { ...args, id: args.id ?? null }),
  deleteContact: (args: { id: string; skipConfirmation: boolean }) =>
    invoke<WalletSession>("delete_contact", args),
  updateWalletSettings: (args: {
    name: string;
    fiatCurrency: FiatCurrency;
    autoLockTimeoutSecs: number | null;
    useCryptoSymbols: boolean;
    hideBelowUsd: number;
    groupAssetsByChain: boolean;
  }) => invoke<WalletSession>("update_wallet_settings", args),
  resetWalletSettings: () => invoke<WalletSession>("reset_wallet_settings"),
  signTransaction: (args: {
    to: string;
    symbol: string;
    network: NetworkId;
    tokenAddress: string | null;
    amount: string;
    note: string;
    destinationTag: number | null;
    utxoCount: number | null;
  }) => invoke<SignedTransaction>("sign_transaction", args),
  previewBitcoinSend: (args: { amount: string }) =>
    invoke<BitcoinSendPreview>("preview_bitcoin_send", args),
  previewMaxTransfer: (args: { network: NetworkId; to: string }) =>
    invoke<string>("preview_max_transfer", args),
  previewTransferFee: (args: {
    to: string;
    network: NetworkId;
    tokenAddress: string | null;
    amount: string;
  }) => invoke<TransferFeePreview>("preview_transfer_fee", args),
  cancelSignedTransaction: (args: { network: NetworkId; from: string; nonce: string }) =>
    invoke<null>("cancel_signed_transaction", args),
  sendTransaction: (args: { signed: SignedTransaction }) =>
    invoke<WalletSession>("send_transaction", args),
  swapTokens: (args: { fromAsset: AssetIdentity; toAsset: AssetIdentity; amount: string }) =>
    invoke<WalletSession>("swap_tokens", args),
  getUniswapState: () => invoke<UniswapState>("get_uniswap_state"),
  quoteUniswapSwap: (args: {
    network: NetworkId;
    destinationNetwork?: NetworkId;
    tokenIn: string;
    tokenOut: string;
    amountBaseUnits: string;
    slippageBps: number;
    maxAmount?: boolean;
  }) => invoke<UniswapComparison>("quote_uniswap_swap", args),
  createUniswapSwap: (args: { quoteId: string }) =>
    invoke<{ operation_id: string; session: WalletSession }>("create_uniswap_swap", args),
  prepareUniswapSwap: (args: { operationId: string }) =>
    invoke<UniswapPreparedStep>("prepare_uniswap_swap", args),
  submitUniswapSwap: (args: { operationId: string; expectedHash: string }) =>
    invoke<WalletSession>("submit_uniswap_swap", args),
  syncUniswapSwap: (args: { operationId: string }) =>
    invoke<WalletSession>("sync_uniswap_swap", args),
  cancelUniswapSwap: (args: { operationId: string }) =>
    invoke<WalletSession>("cancel_uniswap_swap", args),
  getCctpState: () => invoke<CctpState>("get_cctp_state"),
  createCctpTransfer: (args: {
    sourceNetwork: string;
    destinationNetwork: string;
    recipient: string;
    amountBaseUnits: string;
  }) => invoke<{ operation_id: string; session: WalletSession }>("create_cctp_transfer", args),
  prepareCctpStep: (args: { operationId: string }) =>
    invoke<CctpPreparedStep>("prepare_cctp_step", args),
  submitCctpStep: (args: { operationId: string; expectedHash: string }) =>
    invoke<WalletSession>("submit_cctp_step", args),
  cancelCctpTransfer: (args: { operationId: string }) =>
    invoke<WalletSession>("cancel_cctp_transfer", args),
  syncCctpTransfer: (args: { operationId: string }) =>
    invoke<WalletSession>("sync_cctp_transfer", args),
  refreshCctpAttestation: (args: { operationId: string }) =>
    invoke<CctpAttestationProgress>("refresh_cctp_attestation", args),
  pollCctpAttestation: (args: { operationId: string }) =>
    invoke<CctpAttestationProgress>("poll_cctp_attestation", args),
  checkTransactionStatus: (args: { txHash: string; network: NetworkId }) =>
    invoke<TxStatus | null>("check_transaction_status", args),
};
