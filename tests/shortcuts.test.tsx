import { describe, expect, test } from "bun:test";

import { ThemeProvider } from "@coinbase/cds-web/system/ThemeProvider";
import { defaultTheme } from "@coinbase/cds-web/themes/defaultTheme";
import { renderToStaticMarkup } from "react-dom/server";

import { ShortcutButton } from "../src/react/shortcuts";

function renderButton({ disabled = false, loading = false } = {}) {
  return renderToStaticMarkup(
    <ThemeProvider activeColorScheme="dark" theme={defaultTheme}>
      <ShortcutButton disabled={disabled} loading={loading} shortcut="v" shortcutLabel="Save">
        Save
      </ShortcutButton>
    </ThemeProvider>,
  );
}

describe("shortcut button", () => {
  test("advertises the uppercase key on an enabled button", () => {
    expect(renderButton()).toContain('aria-keyshortcuts="V"');
  });

  test("withholds the shortcut from disabled and loading buttons", () => {
    expect(renderButton({ disabled: true })).not.toContain("aria-keyshortcuts");
    expect(renderButton({ loading: true })).not.toContain("aria-keyshortcuts");
  });
});
