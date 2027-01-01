import type { FiatCurrency } from "./types";

export function toWei(amount: string, decimals: number): string {
  if (!/^(?:\d+(?:\.\d+)?|\.\d+)$/.test(amount)) {
    throw new Error("Enter a valid decimal amount.");
  }
  const [intPart, fractional = ""] = amount.split(".");
  const significantFraction = fractional.replace(/0+$/, "");
  if (significantFraction.length > decimals) {
    throw new Error(`Amount exceeds the asset's ${decimals}-decimal precision.`);
  }
  const fracPart = significantFraction.padEnd(decimals, "0");
  const combined = intPart + fracPart;
  return combined.replace(/^0+/, "") || "0";
}

export function formatWei(wei: string, decimals: number, displayDecimals = 6): string {
  const padded = wei.padStart(decimals + 1, "0");
  const intPart = padded.slice(0, padded.length - decimals) || "0";
  const fracPart = padded.slice(padded.length - decimals).replace(/0+$/, "") || "0";
  if (displayDecimals === 0) return intPart;
  return `${intPart}.${fracPart.slice(0, displayDecimals)}`;
}

/**
 * Shortens an amount for display: six decimals, or four significant digits when
 * it is smaller than that shows. Always rounds down, so it never overstates.
 */
export function shortCrypto(baseUnits: string, decimals: number): string {
  const [whole, fraction = ""] = formatWei(baseUnits, decimals, decimals).split(".");
  const firstDigit = fraction.search(/[1-9]/);
  const places = whole === "0" && firstDigit > 2 ? firstDigit + 4 : 6;
  const shown = fraction.slice(0, places).replace(/0+$/, "");
  return shown ? `${whole}.${shown}` : whole;
}

export function weiToNumber(wei: string, decimals: number): number {
  return Number(formatWei(wei, decimals, decimals));
}

export function moneyFormatOptions(currency: FiatCurrency) {
  return {
    style: "currency",
    currency,
    maximumFractionDigits: 2,
  } satisfies Intl.NumberFormatOptions;
}

export function money(value: number, currency: FiatCurrency) {
  return new Intl.NumberFormat(undefined, moneyFormatOptions(currency)).format(value);
}

export function usdToFiat(usdValue: number, usdExchangeRate: number): number {
  return usdValue * usdExchangeRate;
}

export function cryptoDisplaySymbol(
  ticker: string,
  unicodeSymbol: string | null | undefined,
  useCryptoSymbols: boolean,
): string {
  return useCryptoSymbols && unicodeSymbol ? unicodeSymbol : ticker;
}

export function shortAddress(address: string | null) {
  if (!address) return "No address";
  return `${address.slice(0, 10)}...${address.slice(-8)}`;
}

export function escapeHtml(value: string) {
  return value.replace(
    /[&<>'"]/g,
    (char) =>
      ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", "'": "&#39;", '"': "&quot;" })[char] ?? char,
  );
}

export function formatError(error: unknown) {
  return `Error: ${String(error)}`;
}
