import { useState } from "react";
import { Map as MapIcon, TriangleAlert } from "lucide-react";
import { Subject } from "@evd/sdk";
import { EmptyState } from "@/components/empty-state";
import { MapEditor, UploadMapButton } from "@/components/map-editor";
import { MapSkeleton } from "@/components/skeletons";
import { Card } from "@/components/ui/card";
import { Loading, Skeleton } from "@/components/ui/skeleton";
import { useFestivalMap } from "@/lib/festival-map";
import { useFestivals } from "@/lib/festivals";
import { loadEveryPlace } from "@/lib/places";
import { useReloadable } from "@/lib/use-api";

/** The current event's map and the places on it. */
export function MapSettings() {
  const { current } = useFestivals();
  const { state: places, reload: reloadPlaces } = useReloadable(loadEveryPlace, { subject: Subject.PLACES });
  const { state: map, reload: reloadMap } = useFestivalMap();
  const [problem, setProblem] = useState<string | null>(null);

  if (places.status === "error" || map.status === "error") {
    return (
      <Card>
        <EmptyState
          icon={TriangleAlert}
          title="Couldn't load the map"
          description="The API didn't answer. This page tries again every 30 seconds."
        />
      </Card>
    );
  }
  if (places.status === "loading" || map.status === "loading") {
    return (
      <Loading className="grid items-start gap-6 xl:grid-cols-[minmax(0,1fr)_20rem]">
        <div>
          <div className="mb-3 flex h-9 items-center justify-between">
            <Skeleton className="h-3.5 w-72" />
            <Skeleton className="h-9 w-36" />
          </div>
          <MapSkeleton />
        </div>
        <Skeleton className="h-72 rounded-xl" />
      </Loading>
    );
  }

  const here = places.data.filter((place) => place.festivalId === current.id);
  if (!map.data && here.length === 0) {
    return (
      <Card>
        <EmptyState
          icon={MapIcon}
          title="Start with your festival's map"
          description="Upload a drawing or a photo of it: SVG, PNG, JPEG or WebP. Then mark the places on it."
        >
          <div className="mt-3">
            <UploadMapButton label="Upload map" onProblem={setProblem} onUploaded={() => void reloadMap()} />
          </div>
          {problem && (
            <p role="alert" className="max-w-sm text-sm text-balance text-destructive">
              {problem}
            </p>
          )}
        </EmptyState>
      </Card>
    );
  }

  return <MapEditor map={map.data} places={here} everywhere={places.data} onMapUploaded={() => void reloadMap()} reloadPlaces={reloadPlaces} />;
}
