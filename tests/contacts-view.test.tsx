import { describe, expect, test } from "bun:test";

import { MediaQueryProvider } from "@coinbase/cds-web/system";
import { ThemeProvider } from "@coinbase/cds-web/system/ThemeProvider";
import { defaultTheme } from "@coinbase/cds-web/themes/defaultTheme";
import { renderToStaticMarkup } from "react-dom/server";

import { ContactsView } from "../src/react/ContactsView";
import type { Contact } from "../src/types";

const contact: Contact = {
  id: "alice",
  name: "Alice",
  addresses: [
    {
      address: `0x${"11".repeat(20)}`,
      networks: ["ethereum", "base"],
    },
  ],
};

function render(contacts: Contact[]) {
  return renderToStaticMarkup(
    <MediaQueryProvider>
      <ThemeProvider theme={defaultTheme} activeColorScheme="dark">
        <ContactsView
          busy={false}
          contacts={contacts}
          onDelete={async () => true}
          onSave={async () => true}
          skipDeleteConfirmation={false}
        />
      </ThemeProvider>
    </MediaQueryProvider>,
  );
}

describe("contacts view", () => {
  test("lists saved contacts with their network availability", () => {
    const markup = render([contact]);
    expect(markup).toContain("Alice");
    expect(markup).toContain("Ethereum");
    expect(markup).toContain("Base");
    expect(markup).not.toContain("No contacts yet.");
  });

  test("shows the empty address book state", () => {
    expect(render([])).toContain("No contacts yet.");
  });
});
