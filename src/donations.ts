import { networkById } from "./networks";
import { emptySendDraft, sendDraftForNetwork } from "./react/model";
import type { Network, NetworkId, SendDraft } from "./types";

export type DonationRecipient = {
  /** Replace the placeholder with the public receiving address before release. */
  address: string;
  destinationTag?: number | null;
  note?: string;
};

/**
 * One placeholder per chain family. EVM networks share the same recipient
 * address, so every EVM network inherits the same editable placeholder.
 */
export const donationPlaceholders: Record<Network["kind"], DonationRecipient> = {
  bitcoin: { address: "bc1qc0049ulc854xt898yqlvd5jvnlyeuw0tpsfzqy" },
  evm: { address: "0x0cb0fc9d89e16ac5f96545872be55fe65a39b05e" },
  filecoin: { address: "f1ak3ikjqiaef33p5rdx3nvo7igcfa7nlyui7huaa" },
  injective: { address: "inj16mymewrpegqtg3qf02tfwfxc34e86r6zrxltwv" },
  svm: { address: "6qyBjbnwAPfHNSir2QC4pYeA2xu2vP8RGFWkzy7KZB3d" },
  tron: { address: "TJ669AVJbRvbkebrtvNKesQdsdCMC59W8h" },
  xrpl: { address: "rNqnUnAfXACLHi8mBbZaud6Qomd4TMiThY" },
  zcash: { address: "t1cQyTKB9VVgZcJWcv13ciMwPS4Gjvw7JwL" },
};

/**
 * Optional per-network overrides. Use this only when a network needs its own
 * address, destination tag, or note instead of the chain-family placeholder.
 */
export const donationOverrides: Partial<Record<NetworkId, DonationRecipient>> = {};

export function donationRecipientForNetwork(network: NetworkId): DonationRecipient | null {
  const definition = networkById(network);
  if (!definition) return null;
  return donationOverrides[network] ?? donationPlaceholders[definition.kind] ?? null;
}

export function isDonationAddressPlaceholder(address: string): boolean {
  return address.startsWith("REPLACE_WITH_");
}

export function donationNetworkIds(enabledNetworks: readonly NetworkId[]): NetworkId[] {
  return enabledNetworks.filter((network) => donationRecipientForNetwork(network) !== null);
}

export function donationDraftForNetwork(
  network: NetworkId,
  assets: Parameters<typeof sendDraftForNetwork>[2],
): SendDraft {
  const recipient = donationRecipientForNetwork(network);
  const draft = sendDraftForNetwork(emptySendDraft(), network, assets);
  if (!recipient) return draft;
  return {
    ...draft,
    to: recipient.address,
    destinationTag: recipient.destinationTag ?? null,
    note: recipient.note ?? "",
  };
}
