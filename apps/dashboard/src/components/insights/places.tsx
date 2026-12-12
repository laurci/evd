import { BarList, VersusLegend } from "@/components/charts";
import { ChartCard, GridLegend, HeatGrid } from "@/components/insight-charts";
import { SegmentGrid } from "@/components/insights/segment-grid";
import type { Slice } from "@/components/insights/slice";
import { HeatLegend, MapView, SceneSkeleton } from "@/components/map-view";
import { Loading } from "@/components/ui/skeleton";
import { useFestivalMap } from "@/lib/festival-map";
import { formatCount, formatPercent } from "@/lib/format";
import { HOURS, average, hourLabel, peopleByHour, shareOf, timeShareAt } from "@/lib/insights";
import { toRoutes } from "@/lib/routes";

/** Where these people spend their time, when, and where they go next. */
export function Places({ insights: { places }, everyone, people, audience, others, who, versus, toggle }: Slice) {
  const { state: map } = useFestivalMap();
  const spots = places
    .map((place) => ({
      place,
      share: average(people, (activity) => timeShareAt(activity, place.id)),
      other: others && average(others, (activity) => timeShareAt(activity, place.id)),
      went: shareOf(people, ({ msAt }) => msAt.has(place.id)),
    }))
    .sort((a, b) => b.share - a.share);
  const columns = spots.map(({ place }) => ({ key: String(place.id), label: place.name }));
  const pick = (id: string) => toggle("place", id);

  const byHour = peopleByHour(people, everyone);
  const crowds = new Map(places.map(({ id }) => [String(id), byHour(id)]));

  const routes = toRoutes(people.map(({ id, stays }) => ({ bracelet: id, placeIds: stays.map(({ placeId }) => placeId) })), places);
  const trips = new Map(routes.map(({ from, to, trips }) => [`${from.id} ${to.id}`, trips]));
  const left = (from: string) => columns.reduce((sum, { key }) => sum + (trips.get(`${from} ${key}`) ?? 0), 0);

  return (
    <div className="grid gap-3 lg:grid-cols-2">
      <ChartCard title="On the map" description="The warmer, the more of their time they spend there.">
        {map.status === "loading" ? (
          <Loading>
            <SceneSkeleton around="24rem" />
          </Loading>
        ) : (
          <MapView
            around="24rem"
            map={map.status === "ready" ? map.data : null}
            pins={spots.map(({ place, share, went }) => ({ ...place, value: formatPercent(share), detail: `${formatPercent(went)} of them went there` }))}
            layer={{ show: "heat", heats: spots.map(({ place, share }) => [place.id, share]) }}
          >
            <HeatLegend less="Less time" more="More" />
          </MapView>
        )}
      </ChartCard>
      <ChartCard title="Time at each place" description="Which part of their time an average one of them spends there.">
        <BarList
          bars={spots.map(({ place, share, other, went }) => ({ id: place.id, label: place.name, value: share, other, note: `${formatPercent(went)} of them went there` }))}
          format={formatPercent}
          versus={versus}
          onPick={({ id }) => pick(String(id))}
        />
        {others && <div className="mt-4"><VersusLegend who={who} versus={versus} /></div>}
      </ChartCard>
      <SegmentGrid
        title="Who prefers which place"
        description="Which part of their time each segment spends there, against the average."
        people={people}
        audience={audience}
        columns={spots.map(({ place }) => ({
          key: String(place.id),
          label: place.name,
          trait: { of: (activity) => timeShareAt(activity, place.id), format: formatPercent },
        }))}
        onPick={toggle}
      />
      <ChartCard title="When each place is busy" description="When each place has the most and the fewest of them, at each hour of an average day. Point at an hour for how many." className="lg:col-span-2">
        <HeatGrid
          dense
          title="Place"
          rows={columns}
          columns={HOURS.map((hour) => ({ key: String(hour), label: hourLabel(hour) }))}
          onPickRow={pick}
          cell={(place, hour) => {
            const crowd = crowds.get(place) ?? [];
            const there = crowd[HOURS.indexOf(Number(hour))] ?? 0;
            return {
              heat: there / Math.max(0.1, ...crowd),
              text: formatCount(there),
              tip: (
                <>
                  <span className="font-semibold">{formatCount(there)} people</span>{" "}
                  <span className="text-muted-foreground">
                    {columns.find(({ key }) => key === place)?.label}, {hourLabel(Number(hour))}
                  </span>
                </>
              ),
            };
          }}
        />
        <GridLegend less="Nobody" more="As busy as it gets there" />
      </ChartCard>
      <ChartCard title="Where they go next" description="Out of everyone who leaves the place on the left, how many go straight to each other one." className="lg:col-span-2">
        <HeatGrid
          title="From"
          rows={columns.filter(({ key }) => left(key) > 0)}
          columns={columns}
          cell={(from, to) => {
            const count = trips.get(`${from} ${to}`) ?? 0;
            const share = count / Math.max(1, left(from));
            return {
              heat: share / 0.5,
              text: from === to ? "" : formatPercent(share),
              tip: (
                <>
                  <span className="font-semibold">{formatCount(count)} trips</span>{" "}
                  <span className="text-muted-foreground">
                    {columns.find(({ key }) => key === from)?.label} → {columns.find(({ key }) => key === to)?.label}
                  </span>
                </>
              ),
            };
          }}
        />
        <GridLegend less="Nobody" more="Half or more" />
      </ChartCard>
    </div>
  );
}
