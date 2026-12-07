import type { ThemeVars } from "@coinbase/cds-common/core/theme";
import { useMediaQuery } from "@coinbase/cds-web/hooks/useMediaQuery";
import { RollingNumber, type RollingNumberProps } from "@coinbase/cds-web/numbers/RollingNumber";
import { Text } from "@coinbase/cds-web/typography";

export function AnimatedNumber({
  ariaLive = "off",
  color,
  font,
  format,
  suffix,
  value,
}: {
  ariaLive?: "off" | "polite";
  color?: ThemeVars.Color;
  font: ThemeVars.Font;
  format?: RollingNumberProps<"span">["format"];
  suffix?: string;
  value: number;
}) {
  const reducedMotion = useMediaQuery("(prefers-reduced-motion: reduce)");
  if (reducedMotion) {
    return (
      <Text aria-live={ariaLive} as="span" color={color} font={font} tabularNumbers>
        {new Intl.NumberFormat(undefined, format).format(value)}
        {suffix}
      </Text>
    );
  }

  return (
    <RollingNumber
      ariaLive={ariaLive}
      as="span"
      color={color}
      digitTransitionVariant="single"
      font={font}
      format={format}
      role={undefined}
      suffix={suffix}
      value={value}
    />
  );
}
