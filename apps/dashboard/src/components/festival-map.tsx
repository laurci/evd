import type { ComponentProps, ReactNode } from "react";
import type { Place } from "@evd/sdk";
import { aspectOf, type FestivalMap, type Point } from "@/lib/festival-map";
import { iconOf } from "@/lib/place-icons";
import { cn } from "@/lib/utils";

/** How wide something of this shape is when it's as tall as the window allows next to `around`, the height of everything else on the page. */
export const widthInWindow = (aspect: number, around: string) => `calc(max(20rem, 100svh - var(--header) - ${around}) * ${aspect})`;

/**
 * The organizer's map, as tall as the window allows and as wide as fits.
 * Children are placed on top of it.
 */
export function MapSurface({ map, children, className, ...props }: {
  map: FestivalMap | null;
} & ComponentProps<"div">) {
  return (
    <div
      data-map
      className={cn("relative mx-auto", className)}
      style={{ aspectRatio: aspectOf(map), width: `min(100%, ${widthInWindow(aspectOf(map), "21rem")})` }}
      {...props}
    >
      <div className="absolute inset-0 overflow-hidden rounded-md border bg-background">
        {map && (
          <img src={map.src} alt="" draggable={false} className="size-full bg-white object-cover" />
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
