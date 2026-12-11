# Bitcoin

- Bitcoin mainnet only. The wallet derives native SegWit receive and change addresses using BIP84.
- The wallet scans its receive and change addresses for unspent outputs and uses them to calculate the BTC balance.
- The wallet previews the network fee, signs, and broadcasts BTC transfers. Input selection can be automatic or use an exact number of spendable outputs. Change goes to the next unused change address.
- The wallet checks that a confirmed transaction is still on the best chain and treats it as settled after six confirmations.
- Lightning, tokens, and in-app BTC swaps are unavailable.
