import type { ThemeConfig } from "@coinbase/cds-web/core/theme";
import { defaultTheme } from "@coinbase/cds-web/themes/defaultTheme";

const headingFont = "var(--wallet-heading-font)";

export const vaultForgeTheme = {
  ...defaultTheme,
  id: "vaultforge-typography",
  fontFamily: {
    ...defaultTheme.fontFamily,
    display1: headingFont,
    display2: headingFont,
    display3: headingFont,
    title1: headingFont,
    title2: headingFont,
    title3: headingFont,
    title4: headingFont,
    headline: headingFont,
  },
} as const satisfies ThemeConfig;
