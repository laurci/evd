import { lazy, Suspense, type ReactNode } from "react";
import type { MapSceneProps } from "@/components/map-scene";
import { widthInWindow } from "@/components/festival-map";
import { MapSkeleton } from "@/components/skeletons";
import { Skeleton } from "@/components/ui/skeleton";
import { aspectOf, type FestivalMap } from "@/lib/festival-map";

/** On its own, because drawing in 3D takes as much code as the rest of the dashboard. */
const MapScene = lazy(() => import("@/components/map-scene"));

/** Seen at an angle, a map is less high than it is. */
const sceneAspect = (map: FestivalMap | null) => aspectOf(map) * 1.15;

export const mapWidth = (map: FestivalMap | null, around: string) => widthInWindow(sceneAspect(map), around);

/** Stands in for a `MapView` whose map is loading. */
export const SceneSkeleton = ({ around }: { around?: string }) => <MapSkeleton around={around} aspect={sceneAspect(null)} />;

/** The heatmap's scale. */
export function HeatLegend({ less, more }: { less: string; more: string }) {
  return (
    <>
      {less}
      <span aria-hidden className="h-2 w-28 rounded-sm border bg-linear-to-r from-transparent to-[#e0833c]" />
      {more}
    </>
  );
}

/** The flow map's scale. */
export function FlowLegend() {
  return (
    <>
      <span className="mr-auto">Estimated from the places people were at, along the map's paths.</span>
      Fewer people
      <svg aria-hidden viewBox="0 0 64 12" className="h-3 w-16 fill-flow">
        <path d="M0 5.5 64 0v12L0 6.5z" />
      </svg>
      More
    </>
  );
}

/** The festival in 3D, as tall as `mapWidth` allows and as wide as fits. Children explain what its colors mean. */
export function MapView({ around = "21rem", children, ...scene }: MapSceneProps & { around?: string; children: ReactNode }) {
  return (
    <figure>
      <div className="relative mx-auto" style={{ aspectRatio: sceneAspect(scene.map), width: `min(100%, ${mapWidth(scene.map, around)})` }}>
        <Suspense fallback={<Skeleton className="size-full" />}>
          <MapScene {...scene} />
        </Suspense>
      </div>
      <figcaption className="mt-3 flex items-center justify-end gap-2 text-xs text-muted-foreground">{children}</figcaption>
    </figure>
  );
}
