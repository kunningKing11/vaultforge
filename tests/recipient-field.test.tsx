import { describe, expect, test } from "bun:test";

import { MediaQueryProvider } from "@coinbase/cds-web/system";
import { ThemeProvider } from "@coinbase/cds-web/system/ThemeProvider";
import { defaultTheme } from "@coinbase/cds-web/themes/defaultTheme";
import { renderToStaticMarkup } from "react-dom/server";

import { RecipientField } from "../src/react/RecipientField";
import type { Contact } from "../src/types";

const contact: Contact = {
  id: "alice",
  name: "Alice",
  addresses: [{ address: `0x${"11".repeat(20)}`, networks: ["ethereum"] }],
};

function render(value: string) {
  return renderToStaticMarkup(
    <MediaQueryProvider>
      <ThemeProvider theme={defaultTheme} activeColorScheme="dark">
        <RecipientField
          contacts={[contact]}
          network="ethereum"
          onChange={() => {}}
          placeholder="Address"
          value={value}
        />
      </ThemeProvider>
    </MediaQueryProvider>,
  );
}

describe("recipient field", () => {
  test("keeps free-form address text without opening suggestions", () => {
    const markup = render("0x1234");
    expect(markup).toContain('value="0x1234"');
    expect(markup).toContain('role="combobox"');
    expect(markup).toContain('aria-expanded="false"');
    expect(markup).not.toContain("Matching contacts");
  });

  test("retains unmatched text without requiring a selected option", () => {
    const markup = render("unknown name");
    expect(markup).toContain('value="unknown name"');
    expect(markup).not.toContain("Matching contacts");
  });
});
