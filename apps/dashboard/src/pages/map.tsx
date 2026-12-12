import { useState } from "react";
import { Map as MapIcon, TriangleAlert } from "lucide-react";
import { useNavigate } from "react-router";
import { EmptyState } from "@/components/empty-state";
import { PageHeader } from "@/components/layout";
import { MapEditor, UploadMapButton } from "@/components/map-editor";
import { Card } from "@/components/ui/card";
import { useFestivalMap } from "@/lib/festival-map";
import { useFestivals } from "@/lib/festivals";
import { loadPlaces } from "@/lib/places";
import { useReloadable } from "@/lib/use-api";

export function EditMap() {
  const navigate = useNavigate();
  const { current } = useFestivals();
  const { state: places, reload: reloadPlaces } = useReloadable(loadPlaces);
  const { state: map, reload: reloadMap } = useFestivalMap();
  const [problem, setProblem] = useState<string | null>(null);

  if (places.status === "error" || map.status === "error") {
    return (
      <>
        <PageHeader title="Edit map" />
        <Card>
          <EmptyState
            icon={TriangleAlert}
            title="Couldn't load the map"
            description="The API didn't answer. This page tries again every 30 seconds."
          />
        </Card>
      </>
    );
  }
  if (places.status === "loading" || map.status === "loading") return <PageHeader title="Edit map" />;

  const here = places.data.filter((place) => place.festivalId === current.id);
  if (!map.data && here.length === 0) {
    return (
      <>
        <PageHeader title="Edit map" />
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
      </>
    );
  }

  return (
    <MapEditor
      map={map.data}
      places={here}
      everywhere={places.data}
      onMapUploaded={() => void reloadMap()}
      reloadPlaces={reloadPlaces}
      onDone={() => void navigate("/")}
    />
  );
}
