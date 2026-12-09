import manifest from "./icon-manifest.json";
import { assetKey } from "./react/model";
import type { AssetIdentity, NetworkId } from "./types";

const paths = new Map(
  Object.entries(manifest.assets).map(([id, asset]) => [id, `/icons/${asset.file}`]),
);
export const UNKNOWN_ASSET_ICON = paths.get(manifest.fallback)!;
const averageColorCache = new Map<string, Promise<string | null>>();

/** Average colour of the icon pixels inside its occupied bounding box, then darkened. */
export function averageIconColor(path: string): Promise<string | null> {
  if (
    path === UNKNOWN_ASSET_ICON ||
    typeof Image === "undefined" ||
    typeof document === "undefined"
  )
    return Promise.resolve(null);
  const cached = averageColorCache.get(path);
  if (cached) return cached;
  const pending = new Promise<string | null>((resolve) => {
    const image = new Image();
    image.decoding = "async";
    image.onload = () => {
      try {
        const size = 32;
        const canvas = document.createElement("canvas");
        canvas.width = size;
        canvas.height = size;
        const context = canvas.getContext("2d", { willReadFrequently: true });
        if (!context) return resolve(null);
        context.drawImage(image, 0, 0, size, size);
        const { data } = context.getImageData(0, 0, size, size);

        // Ignore transparent padding around the artwork.
        let left = size;
        let top = size;
        let right = -1;
        let bottom = -1;
        for (let y = 0; y < size; y++) {
          for (let x = 0; x < size; x++) {
            if (data[(y * size + x) * 4 + 3] <= 12) continue;
            left = Math.min(left, x);
            top = Math.min(top, y);
            right = Math.max(right, x);
            bottom = Math.max(bottom, y);
          }
        }
        if (right < left || bottom < top) return resolve(null);

        let red = 0;
        let green = 0;
        let blue = 0;
        let weight = 0;
        for (let y = top; y <= bottom; y++) {
          for (let x = left; x <= right; x++) {
            const index = (y * size + x) * 4;
            const alpha = data[index + 3] / 255;
            if (alpha <= 0.05) continue;
            red += data[index] * alpha;
            green += data[index + 1] * alpha;
            blue += data[index + 2] * alpha;
            weight += alpha;
          }
        }
        if (weight === 0) return resolve(null);
        const average = [red / weight, green / weight, blue / weight];
        const min = Math.min(...average);
        const max = Math.max(...average);
        const midpoint = (min + max) / 2;
        // Scaling around the midpoint increases HSL saturation at fixed lightness.
        const boost =
          min === max ? 1 : Math.min(1.15, Math.min(midpoint, 255 - midpoint) / (max - midpoint));
        const saturated = average.map((channel) =>
          Math.round((midpoint + (channel - midpoint) * boost) * 0.85),
        );
        resolve(`rgb(${saturated.join(", ")})`);
      } catch {
        resolve(null);
      }
    };
    image.onerror = () => resolve(null);
    image.src = path;
  });
  averageColorCache.set(path, pending);
  return pending;
}
const chains: Readonly<Record<string, string>> = manifest.chains;
const nativeCoins: Readonly<Record<string, string>> = manifest.nativeCoins;
const tokens = new Map(
  manifest.tokens.map((token) => [
    assetKey({ network: token.network as NetworkId, token_address: token.tokenAddress }),
    token.icon,
  ]),
);

/** Local official chain artwork, or the bundled question mark for unknown networks. */
export function chainIconPath(network: string): string {
  return paths.get(chains[network]) ?? UNKNOWN_ASSET_ICON;
}

/** Token identity is network + identifier; native coins use a separate mapping. */
export function assetIconPath(asset: AssetIdentity): string {
  const icon =
    asset.token_address == null ? nativeCoins[asset.network] : tokens.get(assetKey(asset));
  return (icon ? paths.get(icon) : undefined) ?? UNKNOWN_ASSET_ICON;
}
