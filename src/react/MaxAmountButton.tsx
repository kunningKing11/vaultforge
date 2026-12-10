import { ShortcutButton } from "./shortcuts";

export function MaxAmountButton({
  disabled = false,
  onClick,
  shortcut = "M",
}: {
  disabled?: boolean;
  onClick: () => void;
  shortcut?: string;
}) {
  return (
    <ShortcutButton
      disabled={disabled}
      onClick={onClick}
      shortcut={shortcut}
      shortcutLabel="Max amount"
      size="s"
      variant="secondary"
    >
      Max
    </ShortcutButton>
  );
}
