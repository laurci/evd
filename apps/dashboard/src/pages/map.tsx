import { useState } from "react";
import { Map as MapIcon, Pencil, SearchX, TriangleAlert } from "lucide-react";
import { BarList } from "@/components/charts";
import { DemographicFilters, matches, noFilter } from "@/components/demographic-filters";
import { EmptyState } from "@/components/empty-state";
import { Heatmap } from "@/components/heatmap";
import { PageHeader } from "@/components/layout";
import { MapEditor, UploadMapButton } from "@/components/map-editor";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { rankedBars, toSegment } from "@/lib/audience";
import { useLiveEvents } from "@/lib/events";
import { loadMap } from "@/lib/festival-map";
import { useLocatedBracelets } from "@/lib/locations";
import { loadPlaces } from "@/lib/places";
import { useReloadable } from "@/lib/use-api";

const percent = new Intl.NumberFormat("en", { style: "percent", maximumFractionDigits: 0 });

export function CrowdMap() {
  const bracelets = useLocatedBracelets();
  const { state: places, reload: reloadPlaces } = useReloadable(loadPlaces);
  const { state: map, reload: reloadMap } = useReloadable(loadMap, "until-loaded");
  const { placeOnline } = useLiveEvents();
  const [filter, setFilter] = useState(noFilter);
  const [editing, setEditing] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);

  const title = "Map";
  const description = "Where people are right now, by the basestation nearest to their bracelet.";

  if (bracelets.status === "error" || places.status === "error" || map.status === "error") {
    return (
      <>
        <PageHeader title={title} description={description} />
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
  if (bracelets.status === "loading" || places.status === "loading" || map.status === "loading") {
    return <PageHeader title={title} description={description} />;
  }

  if (editing) {
    return (
      <MapEditor
        map={map.data}
        places={places.data}
        onMapUploaded={() => void reloadMap()}
        reloadPlaces={reloadPlaces}
        onDone={() => setEditing(false)}
      />
    );
  }

  if (!map.data && places.data.length === 0) {
    return (
      <>
        <PageHeader title={title} description={description} />
        <Card>
          <EmptyState
            icon={MapIcon}
            title="Start with your festival's map"
            description="Upload it as an SVG of up to 4 MB, with text turned into outlines and images embedded. Then mark the places on it."
          >
            <div className="mt-3">
              <UploadMapButton
                label="Upload map"
                onProblem={setProblem}
                onUploaded={() => {
                  setProblem(null);
                  setEditing(true);
                  void reloadMap();
                }}
              />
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

  const year = new Date().getFullYear();
  const everyone = bracelets.data.map(({ bracelet, placeId }) => ({
    placeId,
    segment: toSegment(bracelet.demographics, 1, year),
  }));
  const selected = everyone.filter(({ segment }) => matches(filter, segment));
  const counts = new Map<number, number>();
  for (const { placeId } of selected) {
    if (placeId !== undefined) counts.set(placeId, (counts.get(placeId) ?? 0) + 1);
  }
  const located = places.data.reduce((sum, { id }) => sum + (counts.get(id) ?? 0), 0);
  const points = places.data.map(({ id, name, x, y, online }) => {
    const people = counts.get(id) ?? 0;
    return {
      id,
      name,
      x,
      y,
      heat: people,
      value: people.toLocaleString("en"),
      detail: `${percent.format(located === 0 ? 0 : people / located)} of people on the map`,
      online: placeOnline.get(id) ?? online,
    };
  });

  return (
    <>
      <PageHeader title={title} description={description}>
        <Button variant="outline" onClick={() => setEditing(true)}>
          <Pencil aria-hidden /> Edit map
        </Button>
      </PageHeader>
      <DemographicFilters
        filter={filter}
        countries={rankedBars(everyone.map(({ segment }) => segment), "country").map((bar) => bar.label)}
        onChange={setFilter}
      />
      {selected.length === 0 && everyone.length > 0 ? (
        <Card>
          <EmptyState icon={SearchX} title="Nobody matches" description="No bracelet belongs to someone who fits all of these filters." />
        </Card>
      ) : (
        <div className="grid items-start gap-3 xl:grid-cols-[1fr_22rem]">
          <Card>
            <CardHeader>
              <CardTitle>Crowd heatmap</CardTitle>
              <CardDescription>
                {located.toLocaleString("en")} of {selected.length.toLocaleString("en")} bracelets are near a place on the map.
              </CardDescription>
            </CardHeader>
            <CardContent>
              <Heatmap map={map.data} points={points} legend={["Fewer people", "More"]} />
            </CardContent>
          </Card>
          <Card>
            <CardHeader>
              <CardTitle>Busiest places</CardTitle>
              <CardDescription>People nearest to each one.</CardDescription>
            </CardHeader>
            <CardContent>
              <BarList
                bars={points
                  .map(({ id, name, heat }) => ({ id, label: name, value: heat }))
                  .sort((a, b) => b.value - a.value || a.label.localeCompare(b.label))}
                total={located}
              />
            </CardContent>
          </Card>
        </div>
      )}
    </>
  );
}
