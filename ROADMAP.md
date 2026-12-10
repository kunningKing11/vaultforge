# Roadmap for this project

This is a roadmap of features that will be built for this project. They are in loose expected implementation order, so things might change regarding the timeline.

---

## Main priority list/short term

The below items are the priorities for this project and an item will probably get checked off approximately biweekly.

"[chain name] basic transfers" means support normal transfers (excluding NFTs) on the specified chain.

- [ ] Full support for transfers on the below chains:
  - [x] Bitcoin (BTC) basic transfers
    - [x] UTXO discovery
    - [x] fee-rate fetch
    - [x] coin selection
    - [x] selectable UTXO count with fee-aware Auto mode
    - [x] signing
    - [x] broadcast
    - [x] status polling
    - [x] standard recipient validation (P2PKH, P2SH, P2WPKH, P2WSH, P2TR)
    - [x] BIP84 receive/change account scanning
    - [x] fresh change address for every spend
    - [x] durable signed attempts and restart reconciliation
    - [ ] additional owned-address types:
      - [ ] BIP44
      - [ ] BIP49
      - [ ] BIP86
  - [x] EVM basic transfers
    - [x] native transfers
    - [x] ERC-20 transfers
    - [x] native gas balance checks
    - [x] token contract address tracking
    - [x] pending nonce handling / local nonce manager
    - [x] EIP-1559 fee estimation via `eth_feeHistory`
  - [x] Solana (SOL) basic transfers
    - [x] native SOL transfers
    - [x] SPL token transfers
    - [x] recipient ATA rent estimation
    - [ ] Token-2022
      - [x] balance discovery and shared mint/account inspection
      - [x] sends with reviewed extensions and transfer-fee handling
      - [x] reviewed same-chain swaps (Jupiter, Relay and LI.FI)
      - [ ] embedded Jupiter v2 platform-fee collector layouts
  - [x] Tron (TRX) basic transfers
    - [x] native TRX transfers
    - [x] TRC-20 token transfers
  - [ ] XRP Ledger (XRP) basic transfers
    - [x] native XRP transfers
    - [ ] issued-currency, MPT, and NFT transfers
  - [ ] Zcash (ZEC) basic transfers
    - [ ] transparent pool transfers
    - [ ] shielded pool transfers
      - [ ] Orchard
      - [ ] Ironwood
      - [ ] Sapling
    - [ ] cross-pool transfers
    - [ ] "migrate legacy pool notes" button to migrate to Ironwood
      - [ ] randomized TX submission to avoid inadvertently revealing shielded amount
- [ ] Slider for network priority fee when sending using priority fee percentiles
- [ ] Real token swaps (same-chain and cross-chain)
  - [ ] via NEAR Intents
  - [ ] via major DEXs
    - [ ] Uniswap
      - [x] same-chain
      - [ ] cross-chain
      - [ ] multiple pools
    - [x] Jupiter (Metis router)
    - [ ] Aero
    - [ ] Raydium
    - [ ] Meteora
  - [ ] via major DEX aggregators
    - [ ] Relay
      - [x] EVM chains
      - [x] Solana
      - [ ] cross-chain
    - [ ] LI.FI
      - [x] EVM chains
      - [x] Solana
      - [ ] cross-chain
  - [ ] gasless/sponsored swaps (using paymaster/ERC-4337 or smart contract deposits)
- [x] Public GitHub repository
- [ ] Pre-sign balance refresh
  - [ ] Bitcoin
  - [x] EVM
  - [x] Solana
  - [x] Tron
  - [ ] XRPL
- [ ] Proper fee estimation engine + preflight checks
  - [ ] EVM: `eth_feeHistory` / priority fee strategy
  - [ ] EVM: simulate transactions and smart contracts before signing where possible
  - [ ] SOL: simulate contracts and signed transactions before signing where possible
  - [x] TRON: estimate TRC-20 energy and current energy price before signing
  - [ ] BTC: better fee target selection
  - [ ] show all native fee/rent/funding debits clearly in UI
- [ ] Improved sync functionality to sync as much as possible of any stored wallet data.
- [ ] Full support for more chains, including (but not limited to)
  - [ ] edgeX (EDGE) - support for trading derivatives
  - [ ] Hyperliquid (HYPE) - support for trading perps (perpetuals)
  - [ ] Injective (INJ)
  - [ ] Algorand (ALGO)
  - [ ] Monero (XMR) - alternative to Zcash
- [ ] Fuzzers to catch problems regarding the internal wallet logic to account for the multitude of possible scenarios and catch bugs before they appear

---

## Stretch goals/long term

These should be expected to be worked on only occasionally and as the main list gets smaller since they will probably take a significant amount of time compared to the main list tasks while not moving the needle as much. This is not to say that they are not important or useful; just that there is more sense in working on the other items first.

- [ ] NFT support on relevant chains
  - [ ] EVM
  - [ ] SOL
  - [ ] TRX
  - [ ] ALGO
- [ ] Support for the Open Wallet Standard
- [ ] Native DeFi support
  - [ ] Native Aerodrome Finance LPing (liquidity providing)
  - [ ] Native Aave lending
- [ ] (hopefully) Filecoin storage integration so you can easily store, download, and access files stored on Filecoin
- [ ] (hopefully) Integration with Tor for anonymity when sending to RPC
