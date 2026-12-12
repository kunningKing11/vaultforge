import { Icon as CdsIcon, type IconProps } from "@coinbase/cds-web/icons/Icon";

import activity from "../assets/icons/activity.svg";
import portfolio from "../assets/icons/assets.svg";
import peopleGroup from "../assets/icons/contacts.svg";
import copy from "../assets/icons/copy.svg";
import home from "../assets/icons/dashboard.svg";
import download from "../assets/icons/download.svg";
import lock from "../assets/icons/lock.svg";
import moon from "../assets/icons/material-symbols/dark_mode.svg";
import sun from "../assets/icons/material-symbols/light_mode.svg";
import arrowDown from "../assets/icons/receive.svg";
import refresh from "../assets/icons/refresh.svg";
import arrowUp from "../assets/icons/send-up.svg";
import paperAirplane from "../assets/icons/send.svg";
import settings from "../assets/icons/settings.svg";
import sendReceive from "../assets/icons/swap.svg";
import wallet from "../assets/icons/wallet.svg";

const artwork: Partial<Record<IconProps["name"], string>> = {
  activity,
  arrowDown,
  arrowUp,
  copy,
  download,
  home,
  lock,
  moon,
  paperAirplane,
  peopleGroup,
  portfolio,
  refresh,
  sendReceive,
  settings,
  sun,
  wallet,
};

export function Icon({ size = "m", styles, ...props }: IconProps) {
  const svg = artwork[props.name];
  if (!svg) return <CdsIcon {...props} size={size} styles={styles} />;

  const mask = `url("${svg}") center / contain no-repeat`;
  return (
    <CdsIcon
      {...props}
      size={size}
      styles={{
        ...styles,
        icon: {
          ...styles?.icon,
          backgroundColor: "currentColor",
          fontSize: 0,
          height: size === "m" ? 20 : undefined,
          mask,
          WebkitMask: mask,
          width: size === "m" ? 20 : undefined,
        },
      }}
    />
  );
}
