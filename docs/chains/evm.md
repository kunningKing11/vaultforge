# EVM chains

- Mainnets: Ethereum, Arbitrum One, Avalanche C-Chain, Base, BNB Smart Chain, Monad, Optimism, and Polygon.
- The wallet derives addresses, reads native coin and ERC-20 balances, and estimates network fees. It signs and broadcasts native coin and ERC-20 transfers.
- Transaction status comes from on-chain receipts. The wallet marks a transaction finalized only after it verifies that the receipt is on the finalized chain.
- Uniswap Trading API swaps use V2 and V3 routes between ERC-20 tokens on the same chain. The wallet also requests Guidestar quotes on Ethereum and Base. The wallet supports multi-hop and split paths within V2 or V3 with exact-amount Permit2 authorization. Funded hosted swaps remain unverified. They do not require an API key.
- Settings can save or remove a personal Uniswap API key in the system credential store. The code can request V2, V3, and V4 route quotes through VaultForge or directly through Uniswap with a saved key. The Swap screen does not use those quotes yet.
- Relay supports same-chain and cross-chain swaps among the listed networks. The input can be a native coin or an ERC-20 token. The output must be an ERC-20 token.
- LI.FI supports same-chain swaps with native coins or ERC-20 tokens when the wallet can verify the returned transaction. LI.FI bridges are unavailable.
- GUM (beta) compares third-party routes for same-chain and cross-chain swaps among the listed networks, and to and from [Bitcoin](bitcoin.md), [Solana](solana.md), and [Tron](tron.md). The wallet signs plain deposits, exact-amount token approvals, and router contract calls.
- Before signing a GUM router call, the wallet simulates it and refuses it if anything beyond the reviewed input and route fee would leave the account. Avalanche C-Chain lacks the usual simulation method, so the wallet uses a traced dry run on a second public node there.
- A simulation cannot show delivery on another network. For cross-chain GUM swaps, the wallet relies on the router and checks the payout on the destination chain afterward. A payout that is older than the order, or that another order already used, stays unverified. Refunds can be smaller than the amount sent because routers may keep fees.
- Contracts can pay native coin without leaving a log. The wallet reads those GUM payouts and refunds from a transaction trace on a second public node and compares it with the balance change where possible. Avalanche C-Chain, Arbitrum One, and BNB Smart Chain nodes may only trace recent transactions, so an older payout can stay unverified.
- The wallet saves each signature before it leaves the device and never signs the same step twice. An interrupted swap can continue from its next unsigned step. Funded GUM swaps remain unverified.
- Circle transfers move Circle-issued USDC among the listed networks except BNB Smart Chain, and between those networks and Solana. Bridged USDC contracts are ineligible.
- In Swap, eligible routes can swap into Circle-issued USDC before bridging or bridge USDC before a destination swap. Each leg has its own review, and the next leg becomes available after the preceding leg finalizes.
- NFT management is unavailable.
