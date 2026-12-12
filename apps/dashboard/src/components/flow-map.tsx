import { useId, useState } from "react";
import type { Place } from "@evd/sdk";
import { aspectOf, MapSurface, markerStyle, PlaceMarks } from "@/components/festival-map";
import type { FestivalMap, Point } from "@/lib/festival-map";
import type { Route } from "@/lib/routes";
import { cn } from "@/lib/utils";

/** In drawing units: the drawing is as big as a square with sides of 1000. */
const MIN_WIDTH = 1.5;
const MAX_WIDTH = 16;
const TOUCH_WIDTH = 14;
/** How far a line bows out, as a fraction of its length, so the way back gets its own line. */
const BOW = 0.14;
/** Only the busiest routes move on their own: dozens of moving lines are a blur. */
const MOVING = 12;

type Focus = { on: "place"; id: number } | { on: "route"; route: Route };

const keyOf = ({ from, to }: Route) => `${from.id}-${to.id}`;

const isNear = ({ from, to }: Route, focus: Focus) =>
  focus.on === "place" ? from.id === focus.id || to.id === focus.id : keyOf(focus.route) === keyOf({ from, to, trips: 0 });

export function FlowMap({ map, places, routes, around }: {
  map: FestivalMap | null;
  places: Place[];
  routes: Route[];
  around?: string;
}) {
  const ids = useId();
  const [focus, setFocus] = useState<Focus | null>(null);
  const aspect = aspectOf(map);
  const [width, height] = [1000 * Math.sqrt(aspect), 1000 / Math.sqrt(aspect)];
  const most = routes[0]?.trips ?? 1;

  const lines = routes.map((route) => {
    const [from, to] = [route.from, route.to].map(({ x, y }) => ({ x: x * width, y: y * height })) as [Point, Point];
    const bend = {
      x: (from.x + to.x) / 2 - (to.y - from.y) * BOW * 2,
      y: (from.y + to.y) / 2 + (to.x - from.x) * BOW * 2,
    };
    const share = route.trips / most;
    const near = focus !== null && isNear(route, focus);
    return {
      route,
      from,
      to,
      key: keyOf(route),
      gradient: `${ids}${keyOf(route)}`,
      path: `M${from.x} ${from.y}Q${bend.x} ${bend.y} ${to.x} ${to.y}`,
      middle: { x: (from.x + 2 * bend.x + to.x) / 4 / width, y: (from.y + 2 * bend.y + to.y) / 4 / height },
      width: MIN_WIDTH + share * (MAX_WIDTH - MIN_WIDTH),
      near,
      opacity: near ? 1 : 0.3 + 0.6 * share,
    };
  });
  const canvas = { viewBox: `0 0 ${width} ${height}`, "aria-hidden": true, fill: "none", strokeLinecap: "round" } as const;
  const quietestFirst = [...lines].reverse();
  const pointed = focus?.on === "route" ? lines.find(({ key }) => key === keyOf(focus.route)) : undefined;

  const tally = (id: number) => {
    const sum = (end: "from" | "to") => routes.reduce((n, r) => n + (r[end].id === id ? r.trips : 0), 0).toLocaleString("en");
    return `${sum("to")} arrived, ${sum("from")} left`;
  };

  return (
    <figure>
      <MapSurface map={map} muted around={around}>
        <svg {...canvas} className="absolute inset-0 size-full rounded-md">
          <defs>
            {lines.map(({ key, gradient, from, to }) => (
              <linearGradient key={key} id={gradient} gradientUnits="userSpaceOnUse" x1={from.x} y1={from.y} x2={to.x} y2={to.y}>
                <stop stopColor="var(--primary)" stopOpacity="0.1" />
                <stop offset="1" stopColor="var(--primary)" />
              </linearGradient>
            ))}
          </defs>
          {quietestFirst.map(({ route, key, gradient, path, width, near, opacity }) => (
            <g
              key={key}
              className="transition-opacity"
              opacity={focus && !near ? 0.06 : opacity}
              onPointerEnter={() => setFocus({ on: "route", route })}
              onPointerLeave={() => setFocus(null)}
            >
              <path d={path} stroke={`url(#${gradient})`} strokeWidth={width} />
              <path d={path} stroke="transparent" strokeWidth={Math.max(TOUCH_WIDTH, width)} pointerEvents="stroke" />
            </g>
          ))}
        </svg>
        {/* A layer of its own, so that moving the dots doesn't redraw the map and the lines. */}
        <svg {...canvas} className="pointer-events-none absolute inset-0 size-full will-change-transform">
          {lines
            .filter(({ near }, rank) => (focus ? near : rank < MOVING))
            .map(({ key, path, width, opacity }) => (
              <path
                key={key}
                d={path}
                stroke="var(--foreground)"
                strokeWidth={Math.max(3, width * 0.3)}
                opacity={opacity}
                className="flow-dots"
              />
            ))}
        </svg>
        <PlaceMarks
          places={places.map((place) => ({ ...place, detail: tally(place.id) }))}
          onPoint={(id) => setFocus(id === undefined ? null : { on: "place", id })}
        />
        {pointed && (
          <div
            role="tooltip"
            className={cn(
              "pointer-events-none absolute z-20 mt-3 rounded-md border bg-popover px-2.5 py-1.5 text-xs whitespace-nowrap shadow-lg",
              pointed.middle.x > 0.2 && (pointed.middle.x > 0.8 ? "-translate-x-full" : "-translate-x-1/2"),
            )}
            style={markerStyle(pointed.middle)}
          >
            <span className="font-semibold">
              {pointed.route.from.name} → {pointed.route.to.name}
            </span>{" "}
            <span className="text-muted-foreground">
              {pointed.route.trips === 1 ? "1 trip" : `${pointed.route.trips.toLocaleString("en")} trips`}
            </span>
          </div>
        )}
      </MapSurface>
      <figcaption className="mt-3 flex flex-wrap items-center justify-end gap-x-5 gap-y-1 text-xs text-muted-foreground">
        <span className="mr-auto">Lines join the places. They don't show the exact way people walked.</span>
        <span className="flex items-center gap-2">
          From
          <span aria-hidden className="h-1.5 w-20 rounded-full bg-linear-to-r from-primary/10 to-primary" />
          to
        </span>
        <span className="flex items-center gap-2">
          Fewer trips
          <svg aria-hidden viewBox="0 0 64 12" className="h-3 w-16 fill-primary">
            <path d="M0 5.5 64 0v12L0 6.5z" />
          </svg>
          More
        </span>
      </figcaption>
    </figure>
  );
}
