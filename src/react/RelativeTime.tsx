import type { ThemeVars } from "@coinbase/cds-common/core/theme";
import { Text } from "@coinbase/cds-web/typography";
import { useEffect, useState } from "react";

import { AnimatedNumber } from "./AnimatedNumber";

const second = 1_000;
const minute = 60 * second;
const hour = 60 * minute;
const day = 24 * hour;

export function RelativeTime({
  color = "fgMuted",
  font = "body",
  prefix,
  timestamp,
}: {
  color?: ThemeVars.Color;
  font?: ThemeVars.Font;
  prefix?: string;
  timestamp: string;
}) {
  const [now, setNow] = useState(Date.now);
  const eventTime = Date.parse(timestamp);
  const elapsed = Math.max(0, now - eventTime);
  const unit = elapsed >= day ? day : elapsed >= hour ? hour : elapsed >= minute ? minute : second;
  const count = Math.floor(elapsed / unit);

  useEffect(() => {
    if (!Number.isFinite(eventTime)) return;
    const nextUpdate = eventTime + (count + 1) * unit;
    const delay = Math.min(day, Math.max(0, nextUpdate - Date.now()));
    const timer = window.setTimeout(() => setNow(Date.now()), delay);
    return () => window.clearTimeout(timer);
  }, [count, eventTime, now, unit]);

  if (!Number.isFinite(eventTime)) return "Unknown time";

  const eventDate = new Date(eventTime);
  const unitLabel =
    unit === day
      ? count === 1
        ? "day"
        : "days"
      : unit === hour
        ? "hr"
        : unit === minute
          ? "min"
          : "sec";
  const suffix = ` ${unitLabel} ago`;
  return (
    <Text
      as="time"
      color={color}
      dateTime={eventDate.toISOString()}
      font={font}
      noWrap
      textTransform="none"
      title={eventDate.toLocaleString()}
    >
      {count === 0 ? (
        prefix ? (
          `${prefix}just now`
        ) : (
          "Just now"
        )
      ) : (
        <AnimatedNumber color={color} font={font} prefix={prefix} suffix={suffix} value={count} />
      )}
    </Text>
  );
}
