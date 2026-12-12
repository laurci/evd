import type { ComponentProps, ReactNode } from "react";
import { CircleSlash } from "lucide-react";
import type { Place } from "@evd/sdk";
import { Rolling } from "@/components/ui/rolling";
import type { FestivalMap, Point } from "@/lib/festival-map";
import { iconOf } from "@/lib/place-icons";
import { cn } from "@/lib/utils";

const BLANK_ASPECT = 8 / 5;

export const aspectOf = (map: FestivalMap | null) => map?.aspect ?? BLANK_ASPECT;

/** How wide a map is that is as tall as the window allows next to `around`, the height of everything else on the page. */
export const mapWidth = (map: FestivalMap | null, around: string) =>
  `calc(max(20rem, 100svh - var(--header) - ${around}) * ${aspectOf(map)})`;

/**
 * The organizer's map, as tall as `mapWidth` allows and as wide as fits.
 * Children are placed on top of it. `muted` makes room for data.
 */
export function MapSurface({ map, muted = false, around = "21rem", children, className, ...props }: {
  map: FestivalMap | null;
  muted?: boolean;
  around?: string;
} & ComponentProps<"div">) {
  return (
    <div
      data-map
      className={cn("relative mx-auto", className)}
      style={{ aspectRatio: aspectOf(map), width: `min(100%, ${mapWidth(map, around)})` }}
      {...props}
    >
      <div className="absolute inset-0 overflow-hidden rounded-md border bg-background">
        {map && (
          <img
            src={map.src}
            alt=""
            draggable={false}
            className={cn("size-full bg-white object-cover", muted && "brightness-[0.27] contrast-[0.9] saturate-[0.35]")}
          />
        )}
      </div>
      {children}
    </div>
  );
}

/** Put inside a zero-size element at `at`. The label turns inwards near the edges of the map. */
export function MarkerLabel({ at, className, children }: { at: Point; className?: string; children: ReactNode }) {
  return (
    <span
      className={cn(
        "absolute flex items-center gap-1 rounded-md border bg-card px-1.5 py-0.5 text-xs whitespace-nowrap",
        at.y > 0.93 ? "bottom-4" : "top-4",
        at.x < 0.06 ? "-left-3" : at.x > 0.94 ? "-right-3" : "left-0 -translate-x-1/2",
        className,
      )}
    >
      {children}
    </span>
  );
}

export function MarkerIcon({ place, className }: { place: Pick<Place, "icon" | "kind">; className?: string }) {
  const { Icon } = iconOf(place);
  return (
    <span
      aria-hidden
      className={cn(
        "absolute grid size-6 -translate-1/2 place-items-center rounded-full border border-foreground/60 bg-card text-foreground [&_svg]:size-3.5",
        className,
      )}
    >
      <Icon />
    </span>
  );
}

export function markerStyle({ x, y }: Point) {
  return { left: `${x * 100}%`, top: `${y * 100}%` };
}

export interface PlaceMark extends Pick<Place, "id" | "name" | "kind" | "icon" | "x" | "y" | "online"> {
  /** Shown next to the name. */
  value?: string;
  /** Shown after the name on hover. */
  detail: string;
}

/** The places on a map that shows data. `onPoint` gets the place under the pointer or focus, then undefined. */
export function PlaceMarks({ places, onPoint }: { places: PlaceMark[]; onPoint?: (id: number | undefined) => void }) {
  return (
    <ul>
      {places.map((p) => (
        <li
          key={p.id}
          tabIndex={0}
          className="group absolute size-0 text-xs outline-none hover:z-10 focus-visible:z-10"
          style={markerStyle(p)}
          onPointerEnter={() => onPoint?.(p.id)}
          onPointerLeave={() => onPoint?.(undefined)}
          onFocus={() => onPoint?.(p.id)}
          onBlur={() => onPoint?.(undefined)}
        >
          <MarkerIcon place={p} />
          <MarkerLabel at={p} className="group-focus-visible:ring-2 group-focus-visible:ring-ring">
            <span className={p.value === undefined ? undefined : "text-muted-foreground"}>{p.name}</span>
            {p.value !== undefined && <span className="font-semibold tabular-nums"><Rolling text={p.value} /></span>}
            {!p.online && <CircleSlash role="img" aria-label="Basestation offline" className="size-3 text-muted-foreground" />}
          </MarkerLabel>
          <div
            role="tooltip"
            className={cn(
              "pointer-events-none absolute z-10 hidden rounded-md border bg-popover px-2.5 py-1.5 whitespace-nowrap shadow-lg group-hover:block group-focus-visible:block",
              p.y < 0.1 ? "top-11" : p.y > 0.93 ? "bottom-11" : "bottom-4",
              p.x < 0.2 ? "-left-3" : p.x > 0.8 ? "-right-3" : "-translate-x-1/2",
            )}
          >
            <span className="font-semibold">{p.name}</span>{" "}
            <span className="text-muted-foreground">
              {p.detail}
              {!p.online && ", basestation offline"}
            </span>
          </div>
        </li>
      ))}
    </ul>
  );
}
