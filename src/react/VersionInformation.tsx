import { Button, IconButton } from "@coinbase/cds-web/buttons";
import { Icon } from "@coinbase/cds-web/icons/Icon";
import { HStack, VStack } from "@coinbase/cds-web/layout";
import { Modal, PopoverPanel } from "@coinbase/cds-web/overlays";
import { useToast } from "@coinbase/cds-web/overlays/useToast";
import { Link, Text } from "@coinbase/cds-web/typography";
import { isTauri } from "@tauri-apps/api/core";
import { openUrl } from "@tauri-apps/plugin-opener";
import { type ComponentProps, Fragment, isValidElement, useEffect, useState } from "react";
import Markdown, { type Components } from "react-markdown";
import remarkGfm from "remark-gfm";

import { appVersion } from "../version";
import { HorizontalScrollArea, ScrollArea } from "./ScrollArea";

const repository = "kunningKing11/vaultforge";
const githubRepository = `https://github.com/${repository}`;
const versionTag = `v${appVersion}`;
const documents = {
  roadmap: {
    title: "Roadmap",
    requestUrl: `https://raw.githubusercontent.com/${repository}/main/ROADMAP.md`,
    browserUrl: `${githubRepository}/blob/main/ROADMAP.md`,
  },
  releaseNotes: {
    title: `Release notes for ${versionTag}`,
    requestUrl: `https://api.github.com/repos/${repository}/releases/tags/${encodeURIComponent(versionTag)}`,
    browserUrl: `${githubRepository}/releases/tag/${encodeURIComponent(versionTag)}`,
  },
} as const;

type DocumentKind = keyof typeof documents;
type DocumentState =
  | { status: "loading" }
  | { status: "ready"; markdown: string }
  | { status: "error"; message: string };

export function VersionInformation() {
  const { show } = useToast();
  const [documentKind, setDocumentKind] = useState<DocumentKind | null>(null);
  return (
    <>
      <PopoverPanel
        accessibilityLabel="Version information"
        content={({ closePopover }) => (
          <VStack gap={1} padding={1}>
            <Button
              onClick={() => {
                closePopover();
                setDocumentKind("roadmap");
              }}
              size="s"
              variant="secondary"
            >
              <HStack alignItems="center" gap={1} justifyContent="center">
                <Icon aria-hidden="true" color="currentColor" name="documentation" size="s" />
                <span>View roadmap</span>
              </HStack>
            </Button>
            <Button
              onClick={() => {
                closePopover();
                setDocumentKind("releaseNotes");
              }}
              size="s"
              variant="secondary"
            >
              Show this version’s release notes
            </Button>
            <Button
              as="a"
              color="fgPrimary"
              href={githubRepository}
              onClick={(event) => {
                if (isTauri()) {
                  event.preventDefault();
                  void openUrl(githubRepository).catch(() =>
                    show("Could not open the repository."),
                  );
                }
                closePopover();
              }}
              rel="noopener noreferrer"
              size="s"
              target="_blank"
              variant="secondary"
            >
              <HStack alignItems="center" gap={1} justifyContent="center">
                <Icon aria-hidden="true" color="currentColor" name="gitHubLogo" size="s" />
                <span>View repository</span>
              </HStack>
            </Button>
          </VStack>
        )}
        contentPosition={{ placement: "bottom-start" }}
      >
        <Button size="s" variant="secondary">
          More info
        </Button>
      </PopoverPanel>
      {documentKind && (
        <VersionDocument kind={documentKind} onClose={() => setDocumentKind(null)} />
      )}
    </>
  );
}

async function fetchMarkdown(kind: DocumentKind, signal: AbortSignal): Promise<string> {
  const response = await fetch(documents[kind].requestUrl, {
    credentials: "omit",
    redirect: "error",
    signal,
  });
  if (response.status === 404 && kind === "releaseNotes") {
    throw new Error(`Release notes for ${versionTag} are unavailable on GitHub.`);
  }
  if (!response.ok) throw new Error("GitHub could not load this document. Try again later.");
  if (kind === "roadmap") return response.text();

  const release: { tag_name?: unknown; body?: unknown } | null = await response.json();
  if (
    release?.tag_name !== versionTag ||
    typeof release.body !== "string" ||
    !release.body.trim()
  ) {
    throw new Error(`Release notes for ${versionTag} are unavailable on GitHub.`);
  }
  return release.body;
}

function VersionDocument({ kind, onClose }: { kind: DocumentKind; onClose: () => void }) {
  const { title, browserUrl } = documents[kind];
  const [state, setState] = useState<DocumentState>({ status: "loading" });
  const [attempt, setAttempt] = useState(0);

  useEffect(() => {
    const offlineMessage = "No internet connection. Reconnect and try again.";
    if (!navigator.onLine) {
      setState({ status: "error", message: offlineMessage });
      return;
    }
    const controller = new AbortController();
    let closed = false;
    const timeout = window.setTimeout(() => controller.abort(), 12_000);
    void fetchMarkdown(kind, controller.signal)
      .then((markdown) => {
        if (!closed) setState({ status: "ready", markdown });
      })
      .catch((error: unknown) => {
        if (closed) return;
        let message = "Could not load this document from GitHub.";
        if (!navigator.onLine) message = offlineMessage;
        else if (controller.signal.aborted) message = "GitHub took too long to respond. Try again.";
        else if (error instanceof TypeError)
          message = "Could not reach GitHub. Check your internet connection and try again.";
        else if (error instanceof Error && !(error instanceof SyntaxError)) message = error.message;
        setState({ status: "error", message });
      })
      .finally(() => window.clearTimeout(timeout));
    return () => {
      closed = true;
      window.clearTimeout(timeout);
      controller.abort();
    };
  }, [attempt, kind]);

  return (
    <Modal
      accessibilityLabel={title}
      background="bgElevation2"
      borderRadius={400}
      color="fg"
      focusTabIndexElements
      maxWidth="680px"
      onRequestClose={onClose}
      padding={4}
      styles={{ overlay: { position: "fixed" } }}
      visible
      width="100%"
    >
      <VStack flexGrow={1} gap={3} minHeight={0} width="100%">
        <HStack alignItems="center" flexShrink={0} gap={2} justifyContent="space-between">
          <Text as="h2" font="title2">
            {title}
          </Text>
          <IconButton
            accessibilityLabel="Close"
            name="close"
            onClick={onClose}
            size="s"
            transparent
          />
        </HStack>
        <ScrollArea
          flex
          label={`Scroll ${title} vertically`}
          maxHeight="65dvh"
          scrollbarPlacement="gutter"
        >
          {state.status === "loading" && (
            <Text color="fgMuted" font="body" role="status">
              Loading from GitHub…
            </Text>
          )}
          {state.status === "error" && (
            <VStack alignItems="start" gap={2}>
              <Text color="fgNegative" font="body" role="alert">
                {state.message}
              </Text>
              <Button
                onClick={() => {
                  setState({ status: "loading" });
                  setAttempt((previous) => previous + 1);
                }}
                size="s"
                variant="secondary"
              >
                Try again
              </Button>
            </VStack>
          )}
          {state.status === "ready" && (
            <article className="version-document">
              <Markdown
                components={markdownComponents}
                disallowedElements={["img"]}
                remarkPlugins={[remarkGfm]}
                skipHtml
                urlTransform={(url) => safeMarkdownUrl(url, browserUrl)}
              >
                {state.markdown}
              </Markdown>
            </article>
          )}
        </ScrollArea>
      </VStack>
    </Modal>
  );
}

const markdownComponents: Components = {
  a: MarkdownLink,
  pre: MarkdownCodeBlock,
  table: MarkdownTable,
};

function safeMarkdownUrl(value: string, base?: string): string {
  try {
    const url = new URL(value, base);
    return url.protocol === "https:" && !url.username && !url.password ? url.href : "";
  } catch {
    return "";
  }
}

function MarkdownTable({ children }: ComponentProps<"table">) {
  return (
    <HorizontalScrollArea label="Scroll table horizontally">
      <table>{children}</table>
    </HorizontalScrollArea>
  );
}

function MarkdownCodeBlock({ children }: ComponentProps<"pre">) {
  if (
    !isValidElement<ComponentProps<"code">>(children) ||
    children.type !== "code" ||
    typeof children.props.children !== "string"
  ) {
    return (
      <HorizontalScrollArea label="Scroll code block horizontally">
        <pre>{children}</pre>
      </HorizontalScrollArea>
    );
  }

  const parts = children.props.children.split(/(https:\/\/[^\s<>"'`()[\]{}]+)/gi);
  return (
    <HorizontalScrollArea label="Scroll code block horizontally">
      <pre tabIndex={0}>
        <code className={children.props.className}>
          {parts.map((part, index) => {
            if (index % 2 === 0) return part;
            const address = part.replace(/[.,;:!?]+$/, "");
            return (
              <Fragment key={index}>
                <MarkdownLink href={safeMarkdownUrl(address)}>{address}</MarkdownLink>
                {part.slice(address.length)}
              </Fragment>
            );
          })}
        </code>
      </pre>
    </HorizontalScrollArea>
  );
}

function MarkdownLink({ children, href }: ComponentProps<"a">) {
  const { show } = useToast();
  if (!href) return <>{children}</>;
  return (
    <Link
      href={href}
      onClick={(event) => {
        if (!isTauri()) return;
        event.preventDefault();
        void openUrl(href).catch(() => show("Could not open this link."));
      }}
      openInNewWindow
    >
      {children}
    </Link>
  );
}
