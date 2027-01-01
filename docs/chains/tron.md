# Tron

- Tron mainnet only. The wallet derives Tron addresses and reads balances for TRX and the configured TRC-20 tokens: USDT, USD1, TRUMP, and legacy USDC.
- The wallet estimates fees, signs, and broadcasts TRX transfers and transfers for those configured tokens.
- The wallet tracks transaction receipts and checks the confirmed Tron endpoint before marking a transfer finalized.
- GUM (beta) compares third-party routes that swap TRX and the configured tokens to and from [EVM networks](evm.md), [Solana](solana.md), and [Bitcoin](bitcoin.md). The wallet signs transactions that GUM prepares and broadcasts, including exact-amount token approvals.
- The wallet rebuilds each prepared transaction from the reviewed step and signs only an exact match. It simulates contract calls first, and refuses a TRON-to-TRON swap that would return less than the reviewed minimum. When a swap starts with an approval, the next call is simulated only after that approval confirms.
- Funded GUM swaps remain unverified.
- Other swap providers, Circle transfers, and NFT management are unavailable.
