import type { ComponentConfig } from "@coinbase/cds-web/core/componentConfig";
import type { ThemeConfig } from "@coinbase/cds-web/core/theme";
import { defaultTheme } from "@coinbase/cds-web/themes/defaultTheme";

const headingFont = "var(--wallet-heading-font)";

export const walletComponentConfig = {
  Tooltip: {
    background: "bgElevation2",
    color: "fg",
    elevation: 2,
    invertColorScheme: false,
  },
} as const satisfies ComponentConfig;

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
