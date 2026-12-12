# VaultForge Wallet Agent Instructions

Keep this file limited to durable contributor instructions. Strip out anything unnecessary and use the code, tests, and README for implementation details.

## Wallet and security

- Build production-grade multichain self-custody behavior using real chain-backed balances, fees, transaction formats, signatures, broadcasts, and status. Provider data is authoritative for funds. Keep simulations in test fixtures, and keep the legacy `swap_tokens` command side-effect-free.
- Store authoritative amounts as integer base units. Convert to decimal and fiat only for display. Identify assets by network and nullable token identifier. Compare EVM contracts case-insensitively and Solana and Tron identifiers exactly.
- Keep signing and secrets in Rust. Use maintained cryptographic primitives and zeroizable secret types. Keep mnemonics, seeds, keys, and signing material inside encrypted storage and authenticated runtime boundaries. Require hardware-wallet support before recommending larger real-fund use.
- Create and import with validated passwords, standard BIP39, and documented chain derivation. Unlock requires authentication, even if a wallet is already loaded, unless an explicit authenticated-session policy applies. Lock clears decrypted secrets and exposes only minimal metadata. Clear removes encrypted storage, runtime secrets, and wallet-specific caches.
- Keep identity, encrypted payload, plaintext envelope, locked metadata, portfolio snapshots, operations, and frontend DTOs separate. Justify any new plaintext field. Handle storage versions and legacy defaults deliberately, and update Rust and TypeScript session contracts, lifecycle, persistence, migrations, and tests together. Preserve complete missing, locked, and unlocked sessions.
- Claim chain support only when derivation, validation, balances, fees, signing, broadcast, and status exist or gaps are explicitly marked. Keep chain-specific rules behind shared provider boundaries.

## Chain documentation

- When adding a chain family, create a Markdown page under `docs/chains/`. Update the existing family page when adding a network or changing support.
- State which networks, assets, and actions work. Cover addresses, balances, fees, sending, transaction status, swaps, and bridges as applicable. Call out partial support and unverified funded flows. Check claims against the implementation.
- Use plain English and short factual statements. Cut filler, marketing language, and jargon. Keep technical names only where they identify a network, asset, or concrete limit.

## Transactions and providers

- Validate signing inputs and fresh chain state in Rust. Bind provider routes to the reviewed quote, asset, amount, recipient, minimum output, fees, and authorized signers. Sign the selected route only. Keep native fees, rent, provider fees, and token transfer taxes separate. Transfer-tax hints do not authorize spending or justify deducting tax again from a net quote.
- Persist encrypted signed bytes, expected transaction ID, and chain-specific audit and recovery data before broadcast. Record submission uncertainty before contacting the network. Reconcile uncertain attempts by ID without automatically signing or resending. Release reservations only when chain evidence proves it is safe.
- Guard asynchronous writes by wallet generation and unchanged operation snapshots. Restore prior state on persistence failure. Preserve finalized evidence, treat RPC errors as inconclusive, and never fabricate missing observations.
- Route status through the registry's declared provider and use chain-specific canonical inclusion and finality evidence. Source finality defaults to finalized. Complete swaps and bridges only with verified delivery and required finality. A provider success label or source deposit alone is insufficient.
- Refresh provider balances after broadcast and track pending transactions separately. Preserve cached portfolio snapshots on incomplete reads. Keep polling and quote refresh free of signing and submission side effects.

## Code organization

- Keep Tauri setup and command registration in `src-tauri/src/lib.rs` and the desktop entry point thin. Command modules orchestrate focused domain modules for storage, crypto, providers, encoders, and durable operations. Share common plumbing while keeping chain-specific validation and signing explicit.
- Keep `src/main.tsx` limited to the React root and global CDS styles. Use `src/walletApi.ts` as the Tauri boundary. Keep screen composition and explicit side effects in `src/react/App.tsx`, typed state and pure reads in `src/react/model.ts`, and layout rules in `src/react/styles.css`.
- Protect real-wallet actions with a synchronous operation gate. Normalize sessions through `walletStateFromSession()` and `applyWalletSession()`. Keep timers and controllers out of render state. Prefer stable CDS components.
- Use VaultForge's custom scrollbars (`src/scrollbars.ts`, `ScrollArea`, and `HorizontalScrollArea`) for all scrollable containers, including modals, popovers, dropdowns, and sidebars, instead of native browser scrollbars.
- Use sentence case for UI copy and preserve proper names and acronyms. Set `textTransform="none"` on CDS text that would otherwise force capitalization, including nested rolling-number labels.
- In TypeScript and JavaScript, group imports by runtime modules (`bun:` and `node:`), third-party packages, local modules, then side-effect and stylesheet imports. Sort specifiers within each group and named bindings by imported name. Use braces for named imports.

## Verification

- Run Bun unit tests with `bun test --parallel`. Start ordinary TypeScript test titles with a lowercase letter and preserve proper names and acronyms.
- Keep Rust test functions alphabetized within each mirrored test file and TypeScript test blocks alphabetized by title within their scope. Check with `bun run lint:test-order`. Check alphabetical Cargo dependency tables with `bun run lint:cargo-order`.
- For wallet model, provider, signing, transaction, or DTO changes, run `cargo check --manifest-path src-tauri/Cargo.toml`, `cargo test --manifest-path src-tauri/Cargo.toml`, and `bun run typecheck`. Cover relevant derivation, encryption, locked-session isolation, mocked provider reads, transaction validation, and broadcast or status failure paths. Report skipped checks and why.
- Local Lefthook checks run against the current checkout, including unstaged changes. See `lefthook.yaml` and the Quality workflow for the configured checks.

When reporting completed work, end with `Changed:`, `Verified:`, and `Commit message:` sections. Use `N/A` where a section does not apply.
