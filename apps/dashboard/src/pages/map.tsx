import { useState } from "react";
import { MapPinOff, SearchX, TriangleAlert } from "lucide-react";
import { BarList } from "@/components/charts";
import { DemographicFilters, matches, noFilter } from "@/components/demographic-filters";
import { EmptyState } from "@/components/empty-state";
import { Heatmap } from "@/components/heatmap";
import { PageHeader } from "@/components/layout";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { api } from "@/lib/api";
import { rankedBars, toSegment } from "@/lib/audience";
import { useLiveEvents } from "@/lib/events";
import { useLocatedBracelets } from "@/lib/locations";
import { useApi } from "@/lib/use-api";

const loadPlaces = () => api.places.list({}).then((r) => r.places);

export function CrowdMap() {
  const bracelets = useLocatedBracelets();
  const places = useApi(loadPlaces);
  const { placeOnline } = useLiveEvents();
  const [filter, setFilter] = useState(noFilter);

  const header = <PageHeader title="Map" description="Where people are right now, by the basestation nearest to their bracelet." />;

  if (bracelets.status === "error" || places.status === "error") {
    return (
      <>
        {header}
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
  if (bracelets.status === "loading" || places.status === "loading") return header;

  if (places.data.length === 0) {
    return (
      <>
        {header}
        <Card>
          <EmptyState icon={MapPinOff} title="No places yet" description="The map appears once the festival's places are set up." />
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
  const points = places.data.map(({ id, name, lat, lon, online }) => ({
    id,
    name,
    lat,
    lon,
    people: counts.get(id) ?? 0,
    online: placeOnline.get(id) ?? online,
  }));
  const located = points.reduce((sum, p) => sum + p.people, 0);

  return (
    <>
      {header}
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
                {located.toLocaleString("en")} of {selected.length.toLocaleString("en")} bracelets heard in the last two minutes.
              </CardDescription>
            </CardHeader>
            <CardContent>
              <Heatmap points={points} />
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
                  .map(({ name, people }) => ({ label: name, value: people }))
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
