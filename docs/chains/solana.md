# Solana

- Solana mainnet only. The wallet derives a Solana address and reads balances for SOL, SPL tokens, and Token-2022 tokens.
- The wallet estimates fees, signs, and broadcasts SOL and token transfers. It shows the network fee, any amount needed to create the recipient’s token account, and any token transfer fee separately.
- For Token-2022 sends with transfer fees, the entered amount is the total token debit. The review shows how much the recipient gets after the fee.
- Same-chain swaps through Jupiter, Relay, and LI.FI support SOL, SPL tokens, and Token-2022 tokens whose rules the wallet can verify. Direct Jupiter uses Metis routes with the wallet as the sole signer and fee payer. JupiterZ, Dflow, and OKX are unavailable.
- The wallet tracks Solana confirmation and finality and checks that the quoted minimum actually reached the wallet before marking a swap complete.
- Circle transfers can send and receive Circle-issued USDC between Solana and eligible [EVM networks](evm.md). Swap can pair this transfer with a same-chain swap when either endpoint is Circle-issued USDC. Each leg requires review and finality before continuing.
- Frozen token accounts, tokens that run custom code during transfers, and confidential transfers cannot be spent. NFT management is unavailable.
- Funded Token-2022 sends and swaps and funded direct Jupiter swaps remain unverified.
