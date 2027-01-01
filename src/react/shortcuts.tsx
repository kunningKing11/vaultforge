import { Button, type ButtonProps } from "@coinbase/cds-web/buttons";
import { Tooltip } from "@coinbase/cds-web/overlays";
import { Text } from "@coinbase/cds-web/typography";
import { cloneElement, type ReactElement, useEffect } from "react";

const SHORTCUT_TOOLTIP_DELAY_MS = 450;
const dialogSelector = '[role="dialog"], [role="alertdialog"], dialog[open]';
const typingSelector =
  'input, textarea, select, [contenteditable]:not([contenteditable="false"]), [role="textbox"], [role="combobox"], [role="listbox"], [role="menu"], [role="slider"]';

function isVisible(element: HTMLElement) {
  return (
    element.getClientRects().length > 0 &&
    getComputedStyle(element).visibility === "visible" &&
    !element.closest('[hidden], [inert], [aria-hidden="true"]')
  );
}

function handleShortcut(event: KeyboardEvent) {
  if (
    event.defaultPrevented ||
    event.isComposing ||
    event.repeat ||
    event.altKey ||
    event.ctrlKey ||
    event.metaKey ||
    event.shiftKey ||
    !/^[a-z]$/i.test(event.key) ||
    (event.target instanceof Element && event.target.closest(typingSelector))
  ) {
    return;
  }

  const dialogs = Array.from(document.querySelectorAll<HTMLElement>(dialogSelector));
  const scope =
    (event.target instanceof Element && event.target.closest(dialogSelector)) ||
    dialogs.reverse().find(isVisible) ||
    document;
  const key = event.key.toUpperCase();
  const candidates = Array.from(
    scope.querySelectorAll<HTMLElement>(`[aria-keyshortcuts="${key}"]`),
  );
  const isAvailable = (element: HTMLElement) =>
    isVisible(element) && !element.matches(':disabled, [aria-disabled="true"], [aria-busy="true"]');
  const focused = candidates.find(
    (candidate) => candidate === event.target && isAvailable(candidate),
  );
  const target = focused ?? candidates.find(isAvailable);
  if (!target) return;

  event.preventDefault();
  target.click();
}

export function useKeyboardShortcuts() {
  useEffect(() => {
    document.addEventListener("keydown", handleShortcut);
    return () => document.removeEventListener("keydown", handleShortcut);
  }, []);
}

export function ShortcutTooltip({
  children,
  enabled = true,
  label,
  placement,
  shortcut,
}: {
  children: ReactElement<{ "aria-keyshortcuts"?: string }>;
  enabled?: boolean;
  label: string;
  placement?: "right" | "top";
  shortcut: string;
}) {
  const key = shortcut.toUpperCase();

  return (
    <Tooltip
      content={
        <Text as="span" className="shortcut-tooltip-content" color="fg" font="label2">
          {label}
          <kbd aria-hidden="true" className="shortcut-keycap">
            {key}
          </kbd>
        </Text>
      }
      disableAutoFocus
      disableFocusTrap
      openDelay={SHORTCUT_TOOLTIP_DELAY_MS}
      placement={placement}
      visible={enabled}
    >
      {cloneElement(children, { "aria-keyshortcuts": enabled ? key : undefined })}
    </Tooltip>
  );
}

export function ShortcutButton({
  shortcut,
  shortcutLabel,
  tooltipPlacement,
  ...props
}: ButtonProps & { shortcut: string; shortcutLabel: string; tooltipPlacement?: "right" | "top" }) {
  return (
    <ShortcutTooltip
      enabled={!props.disabled && !props.loading}
      label={shortcutLabel}
      placement={tooltipPlacement}
      shortcut={shortcut}
    >
      <Button {...props} />
    </ShortcutTooltip>
  );
}
