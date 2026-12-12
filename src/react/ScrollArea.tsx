import {
  type ComponentPropsWithoutRef,
  type CSSProperties,
  type ReactNode,
  useId,
  useLayoutEffect,
  useRef,
} from "react";

import {
  syncHorizontalScrollbars,
  syncVerticalScrollbar,
  unobserveScrollbars,
} from "../scrollbars";

export type ScrollbarPlacement = "gutter" | "inset";

/** Shared track for page, embedded, and horizontal scroll regions. */
export function Scrollbar({
  className,
  controls,
  label,
  orientation,
  target = "area",
}: {
  className: string;
  controls: string;
  label: string;
  orientation: "horizontal" | "vertical";
  target?: string;
}) {
  const horizontal = orientation === "horizontal";
  return (
    <div
      aria-controls={controls}
      aria-label={label}
      aria-orientation={orientation}
      aria-valuemax={0}
      aria-valuemin={0}
      aria-valuenow={0}
      className={className}
      {...(horizontal
        ? { "data-horizontal-scrollbar": "" }
        : { "data-vertical-scrollbar": target })}
      hidden
      role="scrollbar"
      tabIndex={-1}
    >
      <div
        {...(horizontal
          ? { "data-horizontal-scrollbar-thumb": "" }
          : { "data-vertical-scrollbar-thumb": "" })}
      />
    </div>
  );
}

/** Reusable vertical scroll area backed by VaultForge's custom scrollbar. */
export function ScrollArea({
  children,
  className,
  contentClassName,
  flex = false,
  label,
  maxHeight,
  minWidth,
  scrollbarPlacement = "inset",
  scrollProps,
  style,
}: {
  children: ReactNode;
  className?: string;
  contentClassName?: string;
  flex?: boolean;
  label: string;
  maxHeight?: string | number;
  minWidth?: string | number;
  scrollbarPlacement?: ScrollbarPlacement;
  scrollProps?: ComponentPropsWithoutRef<"div">;
  style?: CSSProperties;
}) {
  const wrapRef = useRef<HTMLDivElement>(null);
  const generatedId = useId();
  const viewportId = scrollProps?.id ?? generatedId;

  useLayoutEffect(() => {
    const wrap = wrapRef.current;
    return () => {
      if (wrap) unobserveScrollbars(wrap);
    };
  }, []);
  useLayoutEffect(() => {
    if (wrapRef.current) syncVerticalScrollbar(wrapRef.current);
  });

  const wrapperClassName = [
    "scroll-area",
    flex ? "scroll-area-flex" : "",
    scrollbarPlacement === "inset" ? "scroll-area-inset" : "",
    className ?? "",
  ]
    .filter(Boolean)
    .join(" ");

  const viewportClassName = [
    "scroll-area-viewport",
    contentClassName ?? "",
    scrollProps?.className ?? "",
  ]
    .filter(Boolean)
    .join(" ");

  return (
    <div
      className={wrapperClassName}
      data-scroll-container=""
      ref={wrapRef}
      style={{ minWidth, ...style }}
    >
      <div
        {...scrollProps}
        className={viewportClassName}
        data-vertical-scroll=""
        id={viewportId}
        style={{ maxHeight, ...scrollProps?.style }}
      >
        {children}
      </div>
      <Scrollbar
        className={`vertical-scrollbar vertical-scrollbar-${scrollbarPlacement}`}
        controls={viewportId}
        label={label}
        orientation="vertical"
      />
    </div>
  );
}

/** Reusable horizontal scroll area backed by VaultForge's custom scrollbar. */
export function HorizontalScrollArea({
  children,
  className,
  contentClassName,
  label,
  wheelScroll = false,
}: {
  children: ReactNode;
  className?: string;
  contentClassName?: string;
  label: string;
  wheelScroll?: boolean;
}) {
  const wrapRef = useRef<HTMLDivElement>(null);
  const viewportId = useId();

  useLayoutEffect(() => {
    const wrap = wrapRef.current;
    return () => {
      if (wrap) unobserveScrollbars(wrap);
    };
  }, []);
  useLayoutEffect(() => {
    if (wrapRef.current) syncHorizontalScrollbars(wrapRef.current);
  });

  return (
    <div
      className={["horizontal-scroll-area", className ?? ""].filter(Boolean).join(" ")}
      data-scroll-container=""
      ref={wrapRef}
    >
      <div
        className={["horizontal-scroll-viewport", contentClassName ?? ""].filter(Boolean).join(" ")}
        data-horizontal-scroll=""
        data-horizontal-wheel={wheelScroll ? "" : undefined}
        id={viewportId}
      >
        {children}
      </div>
      <Scrollbar
        className="horizontal-scrollbar"
        controls={viewportId}
        label={label}
        orientation="horizontal"
      />
    </div>
  );
}
