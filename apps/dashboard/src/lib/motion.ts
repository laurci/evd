import { useLayoutEffect, useRef } from "react";
import { flushSync } from "react-dom";

export const EASE_OUT = "cubic-bezier(0.2, 0.8, 0.2, 1)";

/** Whether this person asked their computer for less motion. CSS animations follow that by themselves. */
export const wantsCalm = () => window.matchMedia("(prefers-reduced-motion: reduce)").matches;

/** Makes a change to the page, with the new one rising over the old one behind a mountain ridge of this color. */
export function riseOver(color: string, change: () => void) {
  if (!("startViewTransition" in document) || wantsCalm()) {
    change();
    return;
  }
  document.documentElement.style.setProperty("--ridge-color", color);
  document.startViewTransition(() => flushSync(change));
}

/** For a list whose items have a `data-key`: they slide to their new place when the order changes. */
export function useSlidingOrder() {
  const list = useRef<HTMLOListElement>(null);
  const tops = useRef<ReadonlyMap<string, number>>(new Map());

  useLayoutEffect(() => {
    const next = new Map<string, number>();
    for (const item of list.current?.querySelectorAll<HTMLElement>("[data-key]") ?? []) {
      const key = item.dataset.key ?? "";
      const top = item.offsetTop;
      const before = tops.current.get(key);
      next.set(key, top);
      if (before !== undefined && before !== top && !wantsCalm()) {
        item.animate([{ translate: `0 ${before - top}px` }, { translate: "0" }], { duration: 450, easing: EASE_OUT });
      }
    }
    tops.current = next;
  });

  return list;
}
