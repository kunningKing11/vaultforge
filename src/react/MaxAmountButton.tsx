import { ShortcutButton } from "./shortcuts";

export function MaxAmountButton({
  disabled = false,
  loading = false,
  onClick,
  shortcut = "M",
}: {
  disabled?: boolean;
  loading?: boolean;
  onClick: () => void;
  shortcut?: string;
}) {
  return (
    <ShortcutButton
      disabled={disabled}
      loading={loading}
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
