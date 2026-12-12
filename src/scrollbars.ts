const MIN_THUMB_SIZE = 36;
const WHEEL_SCROLL_MULTIPLIER = 1;

type HorizontalScrollElements = {
  scroll: HTMLElement;
  scrollbar: HTMLElement;
  thumb: HTMLElement;
};

type VerticalScrollElements = {
  scroll: HTMLElement;
  scrollbar: HTMLElement;
  thumb: HTMLElement;
};

type HorizontalDragState = HorizontalScrollElements & {
  pointerId: number;
  grabOffset: number;
};

type HorizontalContentDragState = {
  scroll: HTMLElement;
  pointerId: number;
  startClientX: number;
  startScrollLeft: number;
};

type VerticalDragState = VerticalScrollElements & {
  pointerId: number;
  grabOffset: number;
};

let horizontalDragState: HorizontalDragState | null = null;
let horizontalContentDragState: HorizontalContentDragState | null = null;
let verticalDragState: VerticalDragState | null = null;
let resizeObserver: ResizeObserver | null = null;

function getHorizontalElements(scroll: HTMLElement): HorizontalScrollElements | null {
  const scrollbar = scroll.parentElement?.querySelector<HTMLElement>("[data-horizontal-scrollbar]");
  const thumb = scrollbar?.querySelector<HTMLElement>("[data-horizontal-scrollbar-thumb]");

  return scrollbar && thumb ? { scroll, scrollbar, thumb } : null;
}

function maxScrollLeft(scroll: HTMLElement): number {
  return Math.max(0, scroll.scrollWidth - scroll.clientWidth);
}

function maxScrollTop(scroll: HTMLElement): number {
  return Math.max(0, scroll.scrollHeight - scroll.clientHeight);
}

function updateHorizontalScrollbar(scroll: HTMLElement): void {
  const elements = getHorizontalElements(scroll);
  if (!elements) return;

  const { scrollbar, thumb } = elements;
  const maxScroll = maxScrollLeft(scroll);
  const trackWidth = scrollbar.clientWidth;

  scrollbar.hidden = maxScroll === 0;
  scrollbar.tabIndex = maxScroll === 0 ? -1 : 0;
  scrollbar.setAttribute("aria-valuemax", String(Math.round(maxScroll)));
  scrollbar.setAttribute("aria-valuenow", String(Math.round(scroll.scrollLeft)));

  if (maxScroll === 0 || trackWidth === 0) return;

  const thumbWidth = Math.min(
    trackWidth,
    Math.max(MIN_THUMB_SIZE, trackWidth * (scroll.clientWidth / scroll.scrollWidth)),
  );
  const thumbOffset = (scroll.scrollLeft / maxScroll) * (trackWidth - thumbWidth);
  thumb.style.width = `${thumbWidth}px`;
  thumb.style.transform = `translateX(${thumbOffset}px)`;
}

function getMainScroll(): HTMLElement | null {
  return document.querySelector<HTMLElement>("[data-main-scroll]");
}

function getVerticalElements(scroll: HTMLElement): VerticalScrollElements | null {
  const scrollbar = scroll.matches("[data-main-scroll]")
    ? document.querySelector<HTMLElement>('[data-vertical-scrollbar="main"]')
    : scroll.parentElement?.querySelector<HTMLElement>("[data-vertical-scrollbar]");
  const thumb = scrollbar?.querySelector<HTMLElement>("[data-vertical-scrollbar-thumb]");
  return scrollbar && thumb ? { scroll, scrollbar, thumb } : null;
}

function getVerticalScrollForScrollbar(scrollbar: HTMLElement): HTMLElement | null {
  if (scrollbar.dataset.verticalScrollbar === "main") return getMainScroll();
  return scrollbar.parentElement?.querySelector<HTMLElement>("[data-vertical-scroll]") ?? null;
}

function updateVerticalScrollbarElements(
  scroll: HTMLElement | null,
  scrollbar: HTMLElement,
  thumb: HTMLElement,
): void {
  const maxScroll = scroll ? maxScrollTop(scroll) : 0;
  const trackHeight = scrollbar.clientHeight;
  const scrollTop = scroll?.scrollTop ?? 0;

  scrollbar.hidden = maxScroll === 0;
  scrollbar.tabIndex = maxScroll === 0 ? -1 : 0;
  scrollbar.setAttribute("aria-valuemax", String(Math.round(maxScroll)));
  scrollbar.setAttribute("aria-valuenow", String(Math.round(scrollTop)));

  if (maxScroll === 0 || trackHeight === 0 || !scroll) return;

  const thumbHeight = Math.min(
    trackHeight,
    Math.max(MIN_THUMB_SIZE, trackHeight * (scroll.clientHeight / scroll.scrollHeight)),
  );
  const thumbOffset = (scroll.scrollTop / maxScroll) * (trackHeight - thumbHeight);
  thumb.style.height = `${thumbHeight}px`;
  thumb.style.transform = `translateY(${thumbOffset}px)`;
}

function updateVerticalScrollbar(scroll: HTMLElement): void {
  const elements = getVerticalElements(scroll);
  if (!elements) return;
  updateVerticalScrollbarElements(elements.scroll, elements.scrollbar, elements.thumb);
}

function updateMainVerticalScrollbar(): void {
  const scrollbar = document.querySelector<HTMLElement>('[data-vertical-scrollbar="main"]');
  const thumb = scrollbar?.querySelector<HTMLElement>("[data-vertical-scrollbar-thumb]");
  if (!scrollbar || !thumb) return;
  updateVerticalScrollbarElements(getMainScroll(), scrollbar, thumb);
}

function scrollHorizontalToThumbPosition(
  elements: HorizontalScrollElements,
  thumbOffset: number,
): void {
  const { scroll, scrollbar, thumb } = elements;
  const maxScroll = maxScrollLeft(scroll);
  const maxThumbOffset = Math.max(0, scrollbar.clientWidth - thumb.getBoundingClientRect().width);

  if (maxScroll === 0 || maxThumbOffset === 0) return;
  scroll.scrollLeft =
    Math.max(0, Math.min(maxThumbOffset, thumbOffset)) * (maxScroll / maxThumbOffset);
}

function scrollVerticalToThumbPosition(
  elements: VerticalScrollElements,
  thumbOffset: number,
): void {
  const { scroll, scrollbar, thumb } = elements;
  const maxScroll = maxScrollTop(scroll);
  const maxThumbOffset = Math.max(0, scrollbar.clientHeight - thumb.getBoundingClientRect().height);

  if (maxScroll === 0 || maxThumbOffset === 0) return;
  scroll.scrollTop =
    Math.max(0, Math.min(maxThumbOffset, thumbOffset)) * (maxScroll / maxThumbOffset);
}

function syncMainVerticalScrollbar(): void {
  const scroll = getMainScroll();
  if (scroll) resizeObserver?.observe(scroll);
  updateMainVerticalScrollbar();
}

function syncVerticalScrollbars(scope: ParentNode = document): void {
  syncMainVerticalScrollbar();
  scope.querySelectorAll<HTMLElement>("[data-vertical-scroll]").forEach((scroll) => {
    updateVerticalScrollbar(scroll);
    resizeObserver?.observe(scroll);
  });
}

function syncAllScrollbars(): void {
  document
    .querySelectorAll<HTMLElement>("[data-horizontal-scroll]")
    .forEach(updateHorizontalScrollbar);
  syncVerticalScrollbars();
}

export function syncHorizontalScrollbars(scope: ParentNode = document): void {
  scope.querySelectorAll<HTMLElement>("[data-horizontal-scroll]").forEach((scroll) => {
    updateHorizontalScrollbar(scroll);
    resizeObserver?.observe(scroll);
  });
}

export function syncVerticalScrollbar(scope: ParentNode = document): void {
  syncVerticalScrollbars(scope);
}

export function installScrollbarBehavior(): void {
  if (resizeObserver) return;

  resizeObserver = new ResizeObserver((entries) => {
    entries.forEach((entry) => {
      const scroll = entry.target as HTMLElement;
      if (scroll.matches("[data-horizontal-scroll]")) updateHorizontalScrollbar(scroll);
      if (scroll.matches("[data-main-scroll]")) updateMainVerticalScrollbar();
      if (scroll.matches("[data-vertical-scroll]")) updateVerticalScrollbar(scroll);
    });
  });

  document.addEventListener(
    "scroll",
    (event) => {
      const scroll = event.target;
      if (!(scroll instanceof HTMLElement)) return;
      if (scroll.matches("[data-horizontal-scroll]")) updateHorizontalScrollbar(scroll);
      if (scroll.matches("[data-main-scroll]")) updateMainVerticalScrollbar();
      if (scroll.matches("[data-vertical-scroll]")) updateVerticalScrollbar(scroll);
    },
    true,
  );

  document.addEventListener(
    "wheel",
    (event) => {
      const target = event.target as HTMLElement;
      const horizontalScroll = target.closest<HTMLElement>("[data-horizontal-scroll]");
      if (!horizontalScroll) return;

      const maxScroll = maxScrollLeft(horizontalScroll);
      if (maxScroll === 0) return;

      const delta = Math.abs(event.deltaX) > Math.abs(event.deltaY) ? event.deltaX : event.deltaY;
      if (delta === 0) return;

      event.preventDefault();
      horizontalScroll.scrollLeft = Math.max(
        0,
        Math.min(maxScroll, horizontalScroll.scrollLeft + delta * WHEEL_SCROLL_MULTIPLIER),
      );
    },
    { passive: false },
  );

  document.addEventListener("pointerdown", (event) => {
    const target = event.target as HTMLElement;
    const verticalScrollbar = target.closest<HTMLElement>("[data-vertical-scrollbar]");
    if (verticalScrollbar && !verticalScrollbar.hidden) {
      const scroll = getVerticalScrollForScrollbar(verticalScrollbar);
      const thumb = verticalScrollbar.querySelector<HTMLElement>("[data-vertical-scrollbar-thumb]");
      if (!scroll || !thumb) return;

      const elements = { scroll, scrollbar: verticalScrollbar, thumb };
      const scrollbarBounds = verticalScrollbar.getBoundingClientRect();
      const thumbBounds = thumb.getBoundingClientRect();
      const pointerOffset = event.clientY - scrollbarBounds.top;
      const startedOnThumb = thumb.contains(target);
      const grabOffset = startedOnThumb ? event.clientY - thumbBounds.top : thumbBounds.height / 2;

      if (!startedOnThumb) scrollVerticalToThumbPosition(elements, pointerOffset - grabOffset);

      verticalScrollbar.setPointerCapture(event.pointerId);
      verticalDragState = { ...elements, pointerId: event.pointerId, grabOffset };
      event.preventDefault();
      return;
    }

    const scrollbar = target.closest<HTMLElement>("[data-horizontal-scrollbar]");
    if (scrollbar && !scrollbar.hidden) {
      const scroll = scrollbar.parentElement?.querySelector<HTMLElement>(
        "[data-horizontal-scroll]",
      );
      const thumb = scrollbar.querySelector<HTMLElement>("[data-horizontal-scrollbar-thumb]");
      if (!scroll || !thumb) return;

      const elements = { scroll, scrollbar, thumb };
      const scrollbarBounds = scrollbar.getBoundingClientRect();
      const thumbBounds = thumb.getBoundingClientRect();
      const pointerOffset = event.clientX - scrollbarBounds.left;
      const startedOnThumb = thumb.contains(target);
      const grabOffset = startedOnThumb ? event.clientX - thumbBounds.left : thumbBounds.width / 2;

      if (!startedOnThumb) scrollHorizontalToThumbPosition(elements, pointerOffset - grabOffset);

      scrollbar.setPointerCapture(event.pointerId);
      horizontalDragState = { ...elements, pointerId: event.pointerId, grabOffset };
      event.preventDefault();
      return;
    }

    const horizontalScroll = target.closest<HTMLElement>("[data-horizontal-scroll]");
    if (
      !horizontalScroll ||
      event.pointerType !== "mouse" ||
      event.button !== 0 ||
      maxScrollLeft(horizontalScroll) === 0
    )
      return;

    horizontalScroll.setPointerCapture(event.pointerId);
    horizontalContentDragState = {
      scroll: horizontalScroll,
      pointerId: event.pointerId,
      startClientX: event.clientX,
      startScrollLeft: horizontalScroll.scrollLeft,
    };
    event.preventDefault();
  });

  document.addEventListener("pointermove", (event) => {
    if (verticalDragState && event.pointerId === verticalDragState.pointerId) {
      const scrollbarBounds = verticalDragState.scrollbar.getBoundingClientRect();
      const thumbOffset = event.clientY - scrollbarBounds.top - verticalDragState.grabOffset;

      scrollVerticalToThumbPosition(verticalDragState, thumbOffset);
      event.preventDefault();
      return;
    }

    if (horizontalDragState && event.pointerId === horizontalDragState.pointerId) {
      const scrollbarBounds = horizontalDragState.scrollbar.getBoundingClientRect();
      scrollHorizontalToThumbPosition(
        horizontalDragState,
        event.clientX - scrollbarBounds.left - horizontalDragState.grabOffset,
      );
      event.preventDefault();
      return;
    }

    if (!horizontalContentDragState || event.pointerId !== horizontalContentDragState.pointerId)
      return;
    horizontalContentDragState.scroll.scrollLeft =
      horizontalContentDragState.startScrollLeft +
      horizontalContentDragState.startClientX -
      event.clientX;
    event.preventDefault();
  });

  document.addEventListener("pointerup", endDrag);
  document.addEventListener("pointercancel", endDrag);

  document.addEventListener("keydown", (event) => {
    const target = event.target as HTMLElement;
    const verticalScrollbar = target.closest<HTMLElement>("[data-vertical-scrollbar]");
    if (verticalScrollbar && !verticalScrollbar.hidden) {
      const scroll = getVerticalScrollForScrollbar(verticalScrollbar);
      if (!scroll) return;

      const increment = Math.max(40, scroll.clientHeight * 0.1);
      const pageIncrement = Math.max(increment, scroll.clientHeight * 0.9);
      const keyToOffset: Partial<Record<string, number>> = {
        ArrowUp: -increment,
        ArrowDown: increment,
        PageUp: -pageIncrement,
        PageDown: pageIncrement,
        Home: -maxScrollTop(scroll),
        End: maxScrollTop(scroll),
      };
      const offset = keyToOffset[event.key];

      if (offset === undefined) return;
      event.preventDefault();
      scroll.scrollTop += offset;
      return;
    }

    const scrollbar = target.closest<HTMLElement>("[data-horizontal-scrollbar]");
    if (!scrollbar || scrollbar.hidden) return;

    const scroll = scrollbar.parentElement?.querySelector<HTMLElement>("[data-horizontal-scroll]");
    if (!scroll) return;

    const increment = Math.max(40, scroll.clientWidth * 0.1);
    const pageIncrement = Math.max(increment, scroll.clientWidth * 0.9);
    const keyToOffset: Partial<Record<string, number>> = {
      ArrowLeft: -increment,
      ArrowRight: increment,
      PageUp: -pageIncrement,
      PageDown: pageIncrement,
      Home: -maxScrollLeft(scroll),
      End: maxScrollLeft(scroll),
    };
    const offset = keyToOffset[event.key];

    if (offset === undefined) return;
    event.preventDefault();
    scroll.scrollLeft += offset;
  });

  window.addEventListener("resize", syncAllScrollbars);
  syncAllScrollbars();
}

function endDrag(event: PointerEvent): void {
  if (verticalDragState && event.pointerId === verticalDragState.pointerId) {
    verticalDragState.scrollbar.releasePointerCapture(event.pointerId);
    verticalDragState = null;
    return;
  }

  if (horizontalDragState && event.pointerId === horizontalDragState.pointerId) {
    horizontalDragState.scrollbar.releasePointerCapture(event.pointerId);
    horizontalDragState = null;
    return;
  }

  if (!horizontalContentDragState || event.pointerId !== horizontalContentDragState.pointerId)
    return;
  horizontalContentDragState.scroll.releasePointerCapture(event.pointerId);
  horizontalContentDragState = null;
}
