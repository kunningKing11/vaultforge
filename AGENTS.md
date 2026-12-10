# VaultForge Wallet Agent Instructions

## Product Direction

VaultForge is a production-grade, multichain, self-custody desktop wallet. New work must use real chain-backed balances, fees, transaction formats, signatures, broadcasts, and status tracking. Existing simulator behavior is temporary scaffolding and may be removed when the same area gains coherent real-wallet behavior.

Non-negotiable rules:

- Keep wallet identity, encrypted secrets, derivation, providers, portfolio snapshots, transaction stages, signing, broadcast/status tracking, and frontend DTOs separate.
- Treat RPC/provider data as the source of truth for funds. Never invent starter balances or mutate local balances as though a transaction moved real funds.
- Store authoritative crypto amounts as integer base units, never `f64`.
- Keep signing and secret handling in Rust. Prefer maintained, audited cryptographic primitives and zeroization-capable secret types.
- Keep mnemonics, seeds, private keys, and signing material inside encrypted storage and authenticated runtime boundaries. Add hardware-wallet support before recommending larger real-fund use.
- Preserve compilation and frontend/backend contracts while replacing legacy behavior.
- Implement chain-specific rules behind clear interfaces; do not force non-EVM chains into EVM assumptions.
- Do not claim support for a chain until derivation, validation, balances, fees, signing, broadcast, and status tracking exist or are explicitly marked unavailable.

## Current Chain Scope

The architecture must support Bitcoin; Ethereum, Monad, Polygon, Arbitrum One, Base, Optimism, and Avalanche C-Chain; Filecoin; Injective; Solana; Tron; XRP Ledger; and Zcash.

Implemented transfer paths are currently basic Bitcoin, EVM native/ERC-20, Solana native/classic SPL and reviewed Token-2022, Tron native and configured TRC-20, and XRP Ledger native transfers. Treat other exposed chains as address/portfolio scaffolding unless their full provider and transaction paths exist.

For new chain work, establish shared account/provider boundaries first, then prioritize EVM, Bitcoin, Solana, and finally Injective, Filecoin, and Zcash with chain-specific correctness.

Lightning has frontend types but is absent from `rawNetworks`. Do not claim Lightning support without a real node/LSP, channel, invoice, payment, and liquidity strategy. Do not imply Zcash shielded support without viewing keys, note scanning, proving, and shielded transaction construction.

## Code Organization

Keep code DRY, but share only genuinely common plumbing. Chain-specific validation, fee, signing, and encoding behavior must remain explicit.

In every TypeScript and JavaScript file, group imports in this order: runtime-provided
`bun:` and `node:` modules, third-party packages, local relative modules, then side-effect
and stylesheet imports. Sort module specifiers alphabetically within each group, regardless
of the imported binding names, and sort named imports alphabetically by their imported
names. Use braces for named imports, including single named imports; omit braces only for
default imports. Bun fmt and Oxlint enforce the repository-wide ordering.

### Frontend

- `src/main.tsx`: React root and Coinbase Design System global styles only.
- `src/react/App.tsx`: React screen composition, user actions, timers, dialogs, and view components. Keep Tauri calls and side effects in explicit callbacks/hooks; protect real-wallet commands with a synchronous operation gate.
- `src/react/model.ts`: typed application state and pure derived reads. Model missing, locked, and unlocked wallets explicitly and normalize every backend session through `walletStateFromSession()` and `applyWalletSession()`.
- `src/react/styles.css`: small layout and responsive rules layered on top of CDS tokens. Prefer stable CDS components; use native controls only where the CDS equivalent is deprecated or experimental.
- Do not render description, helper, or sentence text in all caps. CDS `caption` text uppercases by default; set `textTransform="none"` whenever the content is not a short label.
- `src/walletApi.ts`: frontend command boundary. Preserve the Rust `WalletSession` DTO and avoid invoking Tauri directly from view components.

Keep timer handles, callbacks, and controller details in their owning modules, not render state.

### Backend

- `src-tauri/src/lib.rs`: module declarations, managed state, Tauri setup, and `generate_handler!` wiring only.
- `src-tauri/src/main.rs`: thin desktop entry point that calls the shared library `run` function.
- `commands/wallet.rs`: create, import, unlock, lock, clear, and session commands.
- `commands/tx.rs`: signing, broadcast, compatibility swap flows, and transaction status.
- `commands/market.rs`: market data and provider-backed portfolio refresh.
- `commands/swap.rs`: thin Uniswap command boundary; `uniswap.rs` owns durable swap orchestration, with providers and encoding in their existing focused modules.

Command modules orchestrate domain modules. Keep storage, encryption, derivation, validation, providers, and transaction formats in focused modules rather than command handlers or `main.rs`.

## Wallet Data And Security Contracts

- `Wallet`: unlocked in-memory identity, encrypted-wallet metadata, derived accounts, active selections, and provider-derived cached portfolio/activity. It must not treat cached assets as authoritative funds.
- `WalletPayload`: encrypted persisted name, timestamp, mnemonic/seed, optional BIP-39 passphrase, account and derivation metadata, and persistent preferences. Cached balances are allowed only as explicitly stale snapshots. Any shape change must intentionally handle `StoredWalletFile.version`.
- `StoredWalletFile`: unencrypted envelope containing only version, wallet name, active network, salt, nonce, and ciphertext unless another plaintext field has a documented security reason.
- `StoredWalletMetadata`: minimal locked summary such as wallet name, active network, and storage version. It must not expose decrypted wallet or provider data.
- `WalletSession`: frontend DTO. It must match the frontend type in the same patch.

Current `WalletSession` contract:

```ts
type WalletSession = {
  has_wallet: boolean;
  locked: boolean;
  wallet_name: string | null;
  addresses?: Record<string, string> | null;
  fiat_currency: "USD" | "EUR" | "GBP" | "JPY" | null;
  usd_exchange_rate: number | null;
  assets: Asset[];
  activity: Activity[];
  enabled_networks: string[];
  auto_lock_timeout_secs: number | null;
  use_crypto_symbols: boolean;
  hide_below_usd: number;
  group_assets_by_chain: boolean;
  contacts: Contact[];
  skip_contact_delete_confirmation: boolean;
};
```

`hide_below_usd` is the USD value below which assets are hidden from portfolio views. It defaults to 1 for new wallets and legacy payloads without the field, so no envelope version bump is required; the settings command rejects non-finite or negative amounts.

`group_assets_by_chain` persists the portfolio display preference. New and imported wallets default it to true; legacy payloads without the field default to false, so no envelope version bump is required.

`Contact` entries persist encrypted inside the wallet payload as `{ id, name, addresses: [{ address, networks }] }`. Each network may map to only one address on a contact, and every selected network must validate the address with its chain rules. Legacy payloads default to an empty contact list. Confirming a deletion with “Don’t show again” sets the encrypted `skip_contact_delete_confirmation` preference in the same save. Older wallets default to showing the dialog, with no storage version change. The send screen offers name matches only while the typed value cannot become an address on the selected network; contacts without that network are omitted, and no match reports `No contacts found.`

`Asset.token_address` is optional and nullable. Native assets use `null`; ERC-20 tokens use contracts and SPL tokens use mints. Identify assets by network and nullable token identifier, never ticker or name; EVM contracts compare case-insensitively, Solana and Tron identifiers exactly. Use shared identity helpers for selection and caches. `symbol` and `unicode_symbol` are display metadata; signing dispatch depends on `token_address`.

`Asset.transfer_tax` is optional display metadata fetched from chain data during portfolio refresh: `{ basisPoints, maximumFee }`, with `maximumFee` present only where chain data exposes a cap (the Solana Token-2022 transfer-fee schedule). Solana populates it from the inspected mint's active `TransferFeeConfig` epoch schedule, also retained in `solana_token.fee_schedule`. EVM populates it by simulating a wallet-to-probe ERC-20 transfer with `eth_simulateV1` balance deltas at refresh; Tron populates it by simulating a TRC-20 transfer with `triggerconstantcontract` and reading the simulated Transfer log credit. Simulations never sign or broadcast, and unsupported RPCs, reverting probes, zero wallet balances, and counterparty-dependent fees simply yield no hint. Send and Swap CTAs show an icon-only warning beside the button when the selected input or output asset carries this metadata, and the tooltip estimates the tax on the entered or quoted amount from the stored rate and cap. This metadata is a hint only: signing paths revalidate actual fees from fresh chain state, and quote pool, approval, and swap fee budgets and native network fees are never presented as token taxes.

Network tokens may omit `coinGeckoId` when no independent price exists; native assets require it. Held tokens then use per-mint metadata/price fallback and remain separate in groups. Never price a receipt token using its underlying asset’s ID. Solana uses curated names and includes registered zero-balance assets only after successful classic SPL and Token-2022 reads with verified mint programs and live decimals. Live amounts and decimals are authoritative; RPC failure retains cached assets.

`SignedTransaction.tokenAddress` retains the token identifier; optional `solanaTokenSend` records program, extensions, active fee schedule, per-source gross amounts/fees, recipient net and rent. Rust validates these against signed bytes and fresh chain state before first submission; recorded signatures are never resubmitted and uncertainty is reconciled. New activity records carry `asset`; legacy simulated swaps may also carry `counter_asset`, both `{ network, token_address }`. These optional fields work in versions 2–7 without a bump; missing identity is unknown, never inferred from ticker. `swap_tokens` remains a no-op: it returns the unchanged session without balance, activity, storage, signing or broadcast effects. Routed swaps and the separate Transfer USDC screen use explicit operation commands.

Activity kinds `send`, `receive`, `swap`, and `cctp` use transaction details. Other kinds use the event title, subtitle, timestamp, and optional producer-defined `event_details` entries of `{ label, value }`. New wallet lifecycle events use `wallet_created` and `wallet_imported` and leave transaction fields empty. Legacy events without details remain readable and display without legacy placeholder transaction fields. The optional field defaults to an empty list in storage and requires no envelope version change.

`Wallet` and `WalletPayload` retain encrypted `operations` for recovery. New saves use storage version 17; versions 2–16 remain readable, with missing operations defaulting to an empty collection and a missing `Operation.kind` defaulting to `cctp`. Operations are tagged `Cctp`, `Send`, or `Swap`; missing legacy `Operation.swap` defaults to absent. A `Send` operation records one signed attempt per broadcast for EVM, XRP Ledger, Solana, Tron native and configured TRC-20, and Bitcoin native transfers: Rust persists the raw bytes, expected hash, nonce/sequence/blockhash, fee, and signature before the first network request, marks submission unknown before broadcasting, and records submitted, uncertain, or failed outcomes. Unlock reconciles signed, submitted, and uncertain transaction hashes without signing or rebroadcasting, and persists changed records only for the same wallet generation and unchanged operation snapshot. Recovery failure relocks and clears secrets only for that generation; a newer wallet session must remain untouched. `EvmNonceManager.restore_operations` protects unresolved CCTP and Uniswap attempts at the account level, while `restore_send_operations` restores ordinary EVM send nonces per nonce without blocking the account; non-EVM sends refuse a second signed transfer while one is unresolved, and an explicitly cancelled signed send is marked failed so recovery does not resurrect its protection. Unlocked session activity is derived from operation records rather than duplicated in the activity cache, so a send operation renders as `kind: "send"` and CCTP as `kind: "cctp"`. CCTP V2 polling supports 56 directed mainnet attestation routes among the seven implemented EVM networks with Circle-native USDC and Solana. EVM source proof uses canonical burn logs; Solana uses a successful native deposit/CPI and its program-owned MessageSent account, retaining slots separately from EVM block coordinates. EVM destinations verify pairs by `receiveMessage` simulation; Solana destinations use low-s signature recovery against enabled on-chain attesters, exact thresholds, and distinct signer ordering. Solana verification also pins mainnet genesis; it does not imply successful mint simulation or execution. Cross-family routes use permissionless destination callers and Solana mint recipients use the recipient wallet's USDC ATA. `CctpData` retains optional burn evidence, the off-chain nonce, polling deadlines, and a simulation marker that defaults to false. Storage version 12 records optional EVM chain/block coordinates and native Solana proof coordinates, plus a separate native signature-verification marker. Versions 2–11 remain readable; missing authentication or source proof never implies mint readiness. `poll_cctp_attestation` is read-only, guarded by wallet generation and unchanged operation snapshots, and performs one bounded polling tick with persisted backoff. CCTP binds attested messages and authenticates them per destination; EVM mint execution supports replay recovery and is available through the Transfer USDC screen.

Swap execution first requests exact-input Relay protocol-v2 routes on the eight implemented EVM networks. Native/ERC-20 inputs and ERC-20 destinations are supported; native destinations and non-EVM routes fail explicitly in this EVM solver executor. The provider may choose V2, V3, V4, or other liquidity; the wallet does not claim that every pool version has been exercised with funds. `tx/relay.rs` recomputes the EIP-712 order ID using the pinned v1 schema and builds the deposit locally, binding network, amount, tokens, recipient, minimum, and source refund ownership to a pinned solver/depository. Foreign deposit addresses, extra signature steps, external destination calls, and unsupported order shapes are rejected. `VAULTFORGE_RELAY_API_KEY` is a Rust-only process configuration, never a frontend or persisted wallet secret. Source deposit finality keeps a routed operation pending. Completion requires a Relay status bound to the saved source hash and a canonical successful destination receipt proving net ERC-20 transfers of at least the minimum to the wallet, plus destination finality. Service failure/refund labels do not prove returned funds. Storage version 14 retains optional `SwapData.relay` terms and destination evidence; missing fields remain absent for older wallets.

All eight EVM networks have a direct same-chain ERC-20 single-V3-pool path using pinned SwapRouter02/QuoterV2 deployments. Eligible requests quote Relay, direct Uniswap, and LI.FI concurrently, retain successful providers independently, and rank exact integer output amounts without subtracting source gas. The frontend defaults to the highest output, permits any available choice, and retains an explicit provider preference across refresh while available. Cross-chain EVM requests use Relay and compare Circle CCTP when both assets match its pinned native USDC contracts. Eligible CCTP routes among EVM networks and Solana require enabled source and destination networks, wallet addresses, and a live zero Standard protocol fee. The quoted output equals the input in USDC base units, with native fees reviewed in the existing transfer flow. Selecting Circle prefills the exact transfer without creating or signing it. Same-chain native inputs may also use LI.FI. The direct Uniswap path requires no API key. Signing always uses the selected backend quote ID and never switches provider. It builds and verifies canonical deadline-wrapped calls and re-quotes the same pool before signing/submission. Both paths use backend quote IDs, encrypted signed approval/send attempts persisted before broadcast, generation/snapshot checks, explicit fee consent, and nonce recovery. Only definitely unsent attempts may be superseded; a finalized routed deposit cannot be cancelled or prepared again. EVM swap approvals advance after a successful canonical included receipt, with live allowance rechecked before signing. Their consumed nonces are restored per nonce rather than blocking the account; other unresolved operations retain their account protection. Finality continues polling independently, and `UniswapOperationView.can_prepare` controls readiness separately from `needs_sync`. A confirmed approval also permits cancellation of the unexecuted swap intent without erasing the approval receipt. Read-only route/quote refresh runs every 15 seconds while editing and can be triggered manually; it never signs or submits. The preview renders only disclosed stages/fees and uses local unknown-icon fallbacks. A funded end-to-end integration remains outstanding.

For cross-chain swaps with one Circle-native USDC endpoint, Swap can offer a two-leg route through the pinned USDC deployment on each chain. A bridge-first route quotes the destination swap after CCTP completes. A swap-first route quotes the source swap during comparison and bridges its finalized minimum output, retaining any excess on the source. Each leg uses its existing review, transaction validation, and durable recovery. The in-app handoff is session-local and never starts the next leg automatically.

The LI.FI EVM executor accepts validated GenericSwapFacetV3 single/multiple-swap calls, including native inputs or outputs; unsupported facets and bridges return an unavailable-route error. Solana Mainnet same-chain swaps support SOL, classic SPL and reviewed Token-2022 assets through Jupiter, Relay and LI.FI. Token-2022 execution requires validated `route_v2` or `shared_accounts_route_v2` exact-input instructions with mint-specific source/destination programs and ATAs. Solana cross-chain routes, transfer hooks, confidential transfers, other spending programs, extra signers and unsupported transaction versions remain unavailable. Solana swaps use native blockhashes, signatures, fee estimation, account-rent reserves, simulation, broadcast, and commitment tracking. Signed bytes are encrypted before broadcast; uncertain submissions reconcile by signature without automatic signing or resending. For every Solana provider, expiry releases protection only after invalid finalized and confirmed blockhashes, finalized-height checks, and fresh missing-signature history. Storage version 17 retains optional provider transactions and Jupiter terms in `SwapData.api` and optional `Operation.solana_token_send` review terms. `swap_routes.rs` owns additional provider terms and quote verification; `swap_solana.rs` owns native execution, while `tx/swap_solana.rs` validates instructions. `VAULTFORGE_LIFI_API_KEY` is optional Rust-only process configuration. Solana instructions accept at most 25 bps of input fees to the pinned LI.FI collector, bind the remainder to Jupiter, and reject unreviewed extra transfers. Read-only guards have no signer or writable-account access; account creation retains exact owners and reviewed rent.

Direct Jupiter uses `/order` + `/execute` for reviewed, wallet-paid Metis v0 orders. Optional `SwapData.api.jupiter` terms retain the original order, message hash, blockhash expiry height and review deadline. The wallet is the sole signer/payer, making its first signature the final transaction ID before execution. The original message/blockhash is never refreshed; submission uncertainty is persisted before HTTP, and an attempted order is never automatically re-executed. Declared platform fees are bound to collection instructions and the quoted mint/rate/amount. Explicit SOL/SPL fee transfers and embedded `route`/`shared_accounts_route` platform fees preserve total input and net minimum output; token fee collector mints are checked on-chain before signing and submission. Only a validation copy has fees removed for the shared trade checks; the original message is signed and executed. Net quoted output is never reduced a second time. The frontend platform-fee display uses the original input base units, input decimals, input asset USD price and declared basis-point rate; it shows a percentage and approximate USD amount in route choices, quote details and active operation review. This valuation is display-only and remains in USD regardless of wallet currency. RFQ/extra signers, sponsorship, other engines, unreviewed fee layouts/programs and v1 messages remain unavailable. `VAULTFORGE_JUPITER_API_KEY` is Rust-only process configuration. Funded direct Jupiter execution remains unverified.

`ApiSwap.solana_tokens` optionally retains verified input/output mint programs, decimals, extension tags, active transfer-fee schedules and ATA sizes. New Solana quotes populate it; legacy records without it validate only classic-token layouts. `solana_swap_tokens.rs` loads and rechecks these terms before signing and submission. Reviewed explicit Token-2022 provider fee transfers use exact mint/decimal/program and transfer-fee checks; embedded Jupiter v2 platform-fee collector layouts remain unavailable. The original order is never modified to widen support. The UI discloses token transfer taxes separately from provider fees and never deducts them from already-net quotes a second time.

`solana_delivery.rs` owns shared swap delivery verification for all three Solana providers. `ApiSwap.delivery` is optional encrypted evidence bound to the saved attempt signature, slot and net output. Signature inclusion or a provider success label alone cannot complete a Solana swap. Unlock and UI recovery require the original signed transaction/message and recipient balance evidence; Token-2022 output evidence also requires the mint program and decimals. Missing legacy delivery evidence requires fresh verification and does not erase finalized chain observations. Native-output evidence excludes pre-existing WSOL and rent returned when unwrapping. Optional `Asset.solana_token` capabilities are stale display hints rather than authorization; post-swap refresh shares dual-program portfolio discovery and retains cached token balances on any incomplete read.

Send status checks capture wallet generation, activity ID and observation, then recheck them before committing. Resolve durable send/CCTP operations by network and hash before legacy activity. Optional encrypted `Activity.tx_status` and `TransactionAttempt.tx_status` are typed observations; absent legacy data never implies finality. Save changed block evidence even when the label is unchanged; restore both on save failure, and never downgrade finalized evidence from stale lookups. `TxStatus` and its execution/finality enums serialize as snake_case; older PascalCase values remain readable. The command returns `TxStatus | null`, mirrored in `walletApi.ts`. A successful missing-receipt lookup clears non-final evidence to pending; RPC errors preserve it and do not prove reorganization or failure.

Providers expose `fetch_*_tx_observation` returning `TxStatus` through shared construction, optional metadata validation, legacy-label conversion and routing. EVM finality requires a finalized head covering a receipt and a matching canonical block; unavailable finalized tags fail closed to inclusion. EVM RPC tries the configured endpoint, then verified same-network fallbacks; networks without a verified spare use only the configured endpoint. Bitcoin verifies best-chain membership and confirmations from the provider tip; six confirmations are the app’s settlement policy, not an irreversible guarantee. Tron finality requires a matching `/walletsolidity` receipt; an omitted protobuf success default is accepted only for complete identified receipts. Solana retains explicit commitment and distinguishes slots from block heights; validated XRPL results are final. Never invent missing metadata or confirmation counts.

Operations’ `required_source_finality` defaults to finalized, including legacy records. Rust route builders must explicitly select any weaker requirement; UI and automatic fallbacks must not weaken it. Mint entry and completion require successful source-burn evidence meeting that requirement independently of attestation and mint finality. Activity distinguishes source-finality wait, attestation wait and availability. Frontend polling handles non-final evidence and legacy sends lacking finality, excludes operation-driven CCTP/swaps, and rejects stale identity/observation snapshots. Session merges use backend evidence, not frontend terminal overrides.

Session states:

- No wallet: `has_wallet = false`, `locked = false`, no addresses, and empty assets/activity.
- Locked: `has_wallet = true`, `locked = true`, optional wallet name, no secrets, and no provider data unless deliberately persisted as plaintext cache.
- Unlocked: real derived addresses and provider-derived portfolio/activity.

Never omit fields required by the frontend.

## Wallet Lifecycle

- Create: validate the password policy, generate a secure BIP39 mnemonic, derive documented chain paths, encrypt and persist the payload, initialize provider refresh, and return a complete session. Never use custom mnemonic word lists.
- Import: validate BIP39 word count and checksum, validate the password, derive and retain accounts, persist the encrypted payload, refresh providers, and return a complete session.
- Unlock: derive the key from the stored salt, decrypt and validate the payload, reconstruct runtime state, refresh or schedule provider data, and return a complete session. An already-loaded wallet still requires password validation or an explicit authenticated-session policy.
- Lock: zeroize and remove decrypted mnemonic/seed/key material, mark the app locked, and retain only minimal metadata.
- Clear: delete encrypted storage, clear runtime secrets and wallet-specific provider caches, and return a no-wallet session.

## Providers, Balances, And Transactions

Each chain family should expose address validation, native/token balance reads, fee estimation, unsigned draft construction, signed broadcast, and transaction status through a common provider boundary.

The send screen requests a pre-sign fee estimate through `preview_transfer_fee` for implemented non-Bitcoin transfer networks; Bitcoin uses its UTXO preview. Estimates derive from live chain data (EVM gas, Solana message fee, Tron energy/fee limit, XRP ledger fee, Bitcoin vB) and mirror the network fee the signing path records; Solana rent and token transfer taxes stay separate. The backend returns integer native base units; the frontend converts them to the wallet fiat currency for display only.

`transactionStatusProvider` in `src/networks.json` schema v2 declares status support per network; `null` means unavailable. The TypeScript normalizer validates provider family and endpoint before Cargo generates the Rust registry. Status lookup, operation recovery, polling and legacy adapters use this declaration, not network membership or `kind`. Providers use the selected `NetworkConfig` endpoint. Registry schema and encrypted storage versions are independent.

Chain-specific requirements:

- EVM: chain ID, RPC URL, native currency, token contracts, pending nonce, gas estimation, EIP-1559 where available, raw broadcast, and receipts. Current sends use `eth_feeHistory` with `eth_gasPrice` fallback but have no nonce reservation manager or user priority-fee policy.
- Bitcoin: BIP84 P2WPKH UTXO discovery, fee rates, coin selection/PSBT or transaction construction, signing, broadcast, and confirmations. Change pays the next unused change-branch address so addresses are not reused. Bitcoin sends may select an exact spendable UTXO count between the amount's minimum and every available UTXO; Auto keeps the minimum at high fee rates, consolidates at low rates, and never adds an input whose marginal fee exceeds 2% of its value.
- Solana: portfolio discovery supports classic SPL and Token-2022, including public frozen holdings and amounts excluding withheld fees. Sends and same-chain swaps support classic SPL and reviewed Token-2022 passive extensions and transfer fees. `solana_tokens.rs` owns program-aware mint/account inspection, extension policy, fee schedules, associated addresses, and account sizing. `solana_send.rs` owns live token-send preflight and submission checks; `tx/solana.rs` owns checked instruction encoding, signing and signed-message verification. Frozen accounts, transfer hooks, confidential transfers and unreviewed extensions cannot be spent. Transfer taxes are computed per source instruction, included in the token debit, and disclosed separately from recipient net amount, SOL fees and rent. Changed mint policy, active fee schedule, rent or network fees require a fresh review; submission never changes signed bytes. Funded Token-2022 send and swap validation remains outstanding.
- XRP Ledger: classic-address validation, BIP44 account derivation, drop-denominated native balance, live reserve/fee/sequence reads, canonical `Payment` encoding and signing, raw submit, and validated transaction status. Support destination tags and bounded memos; do not treat issued currencies, MPTs, NFTs, X-addresses, or path payments as native XRP transfers.
- Filecoin, Injective, Tron, and Zcash: use their native derivation, address, fee, signing, and broadcast rules.

Convert integer base units to decimal display strings only at the UI edge.

Model transaction stages explicitly: draft, estimated, approved, signed, broadcast, pending, confirmed, and failed/dropped/replaced. Records must retain enough chain-specific information to audit what was signed and sent, including network, accounts, asset identifier, base-unit amount, fees, nonce/sequence/blockhash/UTXOs, digest, signatures, broadcast ID, and confirmation status.

After broadcast, refresh provider balances and track pending state separately. Never create fake hashes, signatures, confirmations, fees, or local-only transaction accounting.

Keep simulator-only behavior isolated to test fixtures.

## Verification

All Bun unit-test commands use `bun test --parallel`, which runs test files in parallel.

Start TypeScript `describe`, `test`, and `it` titles with a lowercase letter for ordinary words. Keep the established capitalization of proper names, acronyms, and code identifiers, such as `Uniswap`, `LI.FI`, and `BIP39`.

When adding tests, keep them alphabetically ordered: Rust test functions by function name within each mirrored test file, and TypeScript test blocks by title within their containing scope. Run `bun run lint:test-order` to check the order or `bun run lint:test-order:fix` to sort them.

Keep dependency names alphabetically ordered within each Cargo dependency table. Run `bun run lint:cargo-order` to check them.

With Lefthook installed, local Git operations run these unit tests:

- Pre-commit: `bun test --parallel` runs the TypeScript tests. Rust unit tests do not run at commit time; the hook runs `cargo check` and `cargo fmt --check`.
- Pre-push: `bun test --parallel` runs the TypeScript tests again, `cargo metadata --locked` checks Cargo manifests against the lockfile, and `cargo audit --file src-tauri/Cargo.lock` audits resolved Rust dependencies, and `cargo test --manifest-path src-tauri/Cargo.toml` runs the Rust tests. Lefthook also runs `bun audit` for JavaScript dependencies.
- GitHub Actions: the Quality workflow runs `bun test --parallel` and `cargo test --manifest-path src-tauri/Cargo.toml` for pull requests and pushes to `main`.

Local hooks run these checks for each commit or push, even if an earlier check fails, and block the operation when any check fails. Tests run against the current checkout, including unstaged changes.

When wallet models, providers, signing, transactions, or DTOs change, run:

```bash
cargo check --manifest-path src-tauri/Cargo.toml
cargo test --manifest-path src-tauri/Cargo.toml
bun run typecheck
```

Document any command that could not run.

Real-wallet changes require relevant tests for:

- BIP39 create/import validation and deterministic address derivation.
- Encryption round trips and locked-session secret isolation.
- Provider balance and fee parsing with mocked RPC responses.
- Draft validation and chain-valid signatures or serialized transactions.
- Broadcast/status provider errors.

Do not remove wallet or session fields without updating lifecycle, persistence, commands, frontend code, migrations, and tests together.
