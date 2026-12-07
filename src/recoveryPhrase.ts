const BIP39_WORD_COUNTS = new Set([12, 15, 18, 21, 24]);

export function sanitizeRecoveryPhraseInput(value: string): string {
  return value
    .toLowerCase()
    .replace(/\s/g, " ")
    .replace(/[^a-z ]/g, "")
    .replace(/ {2,}/g, " ")
    .replace(/^ /, "");
}

export function recoveryPhraseWordCount(mnemonic: string): number {
  const normalized = mnemonic.trim();
  return normalized === "" ? 0 : normalized.split(/\s+/).length;
}

export function hasValidRecoveryPhraseWordCount(mnemonic: string): boolean {
  return BIP39_WORD_COUNTS.has(recoveryPhraseWordCount(mnemonic));
}
