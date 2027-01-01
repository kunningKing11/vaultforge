# Bitcoin

- Bitcoin mainnet only. The wallet derives native SegWit receive and change addresses using BIP84.
- The wallet scans its receive and change addresses for unspent outputs and uses them to calculate the BTC balance. A refresh also keeps the unspent outputs in memory for previews. Signing reads them again.
- The wallet previews the network fee, signs, and broadcasts BTC transfers. Input selection can be automatic or use an exact number of spendable outputs. Change goes to the next unused change address.
- The wallet checks that a confirmed transaction is still on the best chain and treats it as settled after six confirmations.
- GUM (beta) compares third-party routes that swap BTC to and from [EVM networks](evm.md), [Solana](solana.md), and [Tron](tron.md). The wallet can send a plain deposit, or sign a transaction that GUM prepares and broadcasts. Deposits can spend from every address. They start at the earliest receive address and use only as many outputs as needed.
- A transaction prepared by GUM may only spend from one address, because GUM rejects any other signer. The wallet picks the earliest address that holds enough by itself. If none does, only deposit routes are offered. The transaction may only pay the reviewed deposit, return change to that address, and add one short note.
- If a prepared transaction never reaches the network, later BTC sends stay blocked because it could still be broadcast.
- Funded GUM swaps remain unverified.
- Lightning and tokens are unavailable.
