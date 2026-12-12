import type { ComponentProps, ReactNode } from "react";
import type { FestivalMap, Point } from "@/lib/festival-map";
import { cn } from "@/lib/utils";

const BLANK_ASPECT = 8 / 5;

/** The organizer's map, as tall as the window allows. Children are placed on top of it. `muted` makes room for data. */
export function MapSurface({ map, muted = false, children, className, ...props }: {
  map: FestivalMap | null;
  muted?: boolean;
} & ComponentProps<"div">) {
  const aspect = map?.aspect ?? BLANK_ASPECT;
  return (
    <div
      data-map
      className={cn("relative mx-auto", className)}
      style={{ aspectRatio: aspect, width: `min(100%, calc((100svh - 21rem) * ${aspect}))` }}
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
        at.y > 0.93 ? "bottom-2" : "top-2",
        at.x < 0.06 ? "-left-2" : at.x > 0.94 ? "-right-2" : "left-0 -translate-x-1/2",
        className,
      )}
    >
      {children}
    </span>
  );
}

export function MarkerDot({ className }: { className?: string }) {
  return (
    <span
      aria-hidden
      className={cn("absolute size-2 -translate-1/2 rounded-full bg-foreground ring-2 ring-background", className)}
    />
  );
}

export function markerStyle({ x, y }: Point) {
  return { left: `${x * 100}%`, top: `${y * 100}%` };
}
