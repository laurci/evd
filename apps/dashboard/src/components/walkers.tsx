import { useEffect, useRef } from "react";
import type { Place } from "@evd/sdk";
import { useLiveEvents } from "@/lib/events";
import { wantsCalm } from "@/lib/motion";

/** More than this is a swarm nobody can follow. */
const MAX_WALKERS = 40;
const STOPS = 16;
const BOW = 0.18;

/** A dot that goes from place to place for everyone who moves, while it happens. Goes inside a MapSurface. */
export function Walkers({ places, people }: { places: Place[]; people: ReadonlySet<string> }) {
  const { onMove } = useLiveEvents();
  const layer = useRef<HTMLDivElement>(null);
  const shown = useRef({ places, people });

  useEffect(() => {
    shown.current = { places, people };
  }, [places, people]);

  useEffect(
    () =>
      onMove(({ bracelet, fromPlace, toPlace }) => {
        const { places, people } = shown.current;
        const [from, to] = [fromPlace, toPlace].map((id) => places.find((place) => place.id === id));
        if (!layer.current || !from || !to || !people.has(bracelet)) return;
        if (layer.current.childElementCount >= MAX_WALKERS || document.hidden || wantsCalm()) return;

        const { clientWidth: width, clientHeight: height } = layer.current;
        const [start, end] = [from, to].map(({ x, y }) => ({ x: x * width, y: y * height })) as [Point, Point];
        const bend = { x: (start.x + end.x) / 2 - (end.y - start.y) * BOW, y: (start.y + end.y) / 2 + (end.x - start.x) * BOW };
        const path = Array.from({ length: STOPS + 1 }, (_, i) => {
          const t = i / STOPS;
          const along = (axis: keyof Point) => (1 - t) ** 2 * start[axis] + 2 * (1 - t) * t * bend[axis] + t ** 2 * end[axis];
          return { translate: `${along("x")}px ${along("y")}px`, opacity: Math.min(1, t * 6, (1 - t) * 6) };
        });

        const dot = document.createElement("span");
        dot.className = "absolute -top-1 -left-1 size-2 rounded-full bg-foreground shadow-[0_0_0_3px_rgb(255_255_255/0.18)]";
        layer.current.append(dot);
        const distance = Math.hypot(end.x - start.x, end.y - start.y);
        const walk = dot.animate(path, { duration: 900 + distance * 4, easing: "ease-in-out", fill: "both" });
        walk.onfinish = () => dot.remove();
      }),
    [onMove],
  );

  return <div ref={layer} aria-hidden className="pointer-events-none absolute inset-0" />;
}

interface Point {
  x: number;
  y: number;
}
