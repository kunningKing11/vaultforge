import { describe, expect, test } from "bun:test";

import { renderToStaticMarkup } from "react-dom/server";

import { HorizontalScrollArea, ScrollArea, Scrollbar } from "../src/react/ScrollArea";

describe("shared scroll areas", () => {
  test("connects horizontal tracks to their viewport", () => {
    const html = renderToStaticMarkup(
      <HorizontalScrollArea label="Scroll code horizontally">
        <pre>code</pre>
      </HorizontalScrollArea>,
    );
    const id = html.match(/data-horizontal-scroll=""[^>]*id="([^"]+)"/)?.[1];
    expect(id).toBeDefined();
    expect(html).toContain(`aria-controls="${id}"`);
    expect(html).toContain('aria-orientation="horizontal"');
  });

  test("connects vertical tracks to their viewport", () => {
    const html = renderToStaticMarkup(
      <ScrollArea label="Scroll contacts vertically" scrollProps={{ id: "contacts" }}>
        <span>Contact</span>
      </ScrollArea>,
    );
    expect(html).toContain('id="contacts"');
    expect(html).toContain('aria-controls="contacts"');
    expect(html).toContain('aria-orientation="vertical"');
  });

  test("renders shared tracks hidden until measured", () => {
    const html = renderToStaticMarkup(
      <Scrollbar
        className="main-scrollbar"
        controls="main"
        label="Scroll main"
        orientation="vertical"
        target="main"
      />,
    );
    expect(html).toContain('data-vertical-scrollbar="main"');
    expect(html).toContain("hidden");
    expect(html).toContain('tabindex="-1"');
  });
});
