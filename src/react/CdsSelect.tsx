import { Combobox } from "@coinbase/cds-web/alpha/combobox";
import {
  DefaultSelectDropdown,
  Select,
  type SelectDropdownComponent,
  type SelectDropdownProps,
  type SelectType,
} from "@coinbase/cds-web/alpha/select";
import { type CSSProperties, forwardRef, useId, useLayoutEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";

import { syncVerticalScrollbar, unobserveScrollbars } from "../scrollbars";
import { Scrollbar } from "./ScrollArea";
import { SelectionIcon } from "./SelectionIcon";

const CustomSelectDropdown = forwardRef<HTMLDivElement, SelectDropdownProps<SelectType, string>>(
  function CustomSelectDropdown(props, forwardedRef) {
    const localRef = useRef<HTMLDivElement | null>(null);
    const viewportId = useId();
    const [host, setHost] = useState<HTMLElement | null>(null);

    useLayoutEffect(() => {
      if (!props.open) {
        setHost(null);
        return;
      }
      // CDS owns the dropdown's scroll viewport; attach our shared track to its motion wrapper.
      const wrapper = localRef.current?.firstElementChild;
      if (!(wrapper instanceof HTMLElement)) return;
      const scroll = Array.from(wrapper.children).find(
        (child): child is HTMLElement =>
          child instanceof HTMLElement &&
          !child.hasAttribute("data-vertical-scrollbar") &&
          ["auto", "scroll"].includes(window.getComputedStyle(child).overflowY),
      );
      if (!scroll) return;
      wrapper.setAttribute("data-scroll-container", "");
      scroll.setAttribute("data-vertical-scroll", "");
      scroll.id = viewportId;
      setHost(wrapper);
      return () => unobserveScrollbars(wrapper);
    }, [props.open, props.options, viewportId]);

    useLayoutEffect(() => {
      if (host) syncVerticalScrollbar(host);
    });

    return (
      <>
        <DefaultSelectDropdown
          {...props}
          className={["custom-select-dropdown", props.className ?? ""].filter(Boolean).join(" ")}
          ref={(node: HTMLDivElement | null) => {
            localRef.current = node;
            if (typeof forwardedRef === "function") forwardedRef(node);
            else if (forwardedRef) forwardedRef.current = node;
          }}
        />
        {host &&
          props.open &&
          createPortal(
            <Scrollbar
              className="vertical-scrollbar vertical-scrollbar-inset"
              controls={viewportId}
              label="Scroll options vertically"
              orientation="vertical"
              target="select"
            />,
            host,
          )}
      </>
    );
  },
) as SelectDropdownComponent;

/** Shared searchable chain/asset control used by Send, Swap, Donations, and Transfer USDC. */
export function CdsSelect({
  accessibilityLabel,
  className,
  disabled,
  label,
  onChange,
  options,
  searchable = false,
  style,
  value,
}: {
  accessibilityLabel?: string;
  className?: string;
  disabled?: boolean;
  label?: string;
  onChange: (value: string) => void;
  options: ReadonlyArray<{ label: string; value: string; icon?: string }>;
  searchable?: boolean;
  style?: CSSProperties;
  value: string;
}) {
  const selectedIcon = options.find((option) => option.value === value)?.icon;
  const Control = searchable ? Combobox : Select;
  return (
    <Control
      accessibilityLabel={accessibilityLabel ?? label}
      className={className}
      disabled={disabled}
      label={label}
      onChange={(next) => {
        if (next !== null) onChange(next);
      }}
      options={options.map(({ icon, ...option }) => ({
        ...option,
        media: icon ? <SelectionIcon src={icon} /> : undefined,
      }))}
      SelectDropdownComponent={CustomSelectDropdown}
      startNode={selectedIcon ? <SelectionIcon src={selectedIcon} /> : undefined}
      style={style ?? { width: "100%" }}
      value={value}
    />
  );
}
