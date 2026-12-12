import { useState, type ReactNode } from "react";
import { Flame, Footprints, Map as MapIcon, Route as RouteIcon, SearchX, TriangleAlert } from "lucide-react";
import { Link } from "react-router";
import type { Path, Place } from "@evd/sdk";
import { BarList } from "@/components/charts";
import { DemographicFilters, matches, noFilter } from "@/components/demographic-filters";
import { EmptyState } from "@/components/empty-state";
import type { MapSceneProps } from "@/components/map-scene";
import { FlowLegend, HeatLegend, mapWidth, MapView, SceneSkeleton } from "@/components/map-view";
import { BarListSkeleton, FiltersSkeleton } from "@/components/skeletons";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";
import { Loading, Skeleton } from "@/components/ui/skeleton";
import { rankedBars, toSegment } from "@/lib/audience";
import { useFestivalMap, type FestivalMap } from "@/lib/festival-map";
import type { LocatedBracelet } from "@/lib/locations";
import { loadPaths, toRoutes, type Route } from "@/lib/routes";
import { useApi, type Loadable } from "@/lib/use-api";
import { cn } from "@/lib/utils";

const percent = new Intl.NumberFormat("en", { style: "percent", maximumFractionDigits: 0 });

/** Everything between the header and the map on the Overview, and below the map, so the whole page fits the window. */
const AROUND = "18rem";

const VIEWS = [
  { view: "heat", label: "Heatmap", icon: Flame },
  { view: "flow", label: "Flow map", icon: RouteIcon },
] as const;

type View = (typeof VIEWS)[number]["view"];

function ViewToggle({ view, onChange }: { view: View; onChange: (view: View) => void }) {
  return (
    <div role="group" aria-label="Show" className="flex rounded-md border p-0.5">
      {VIEWS.map(({ view: option, label, icon: Icon }) => (
        <button
          key={option}
          type="button"
          aria-pressed={view === option}
          className={cn(
            "flex h-7.5 items-center gap-1.5 rounded-sm px-2.5 text-sm text-muted-foreground outline-none transition-colors hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring",
            view === option && "bg-primary font-medium text-primary-foreground hover:text-primary-foreground",
          )}
          onClick={() => onChange(option)}
        >
          <Icon aria-hidden className="size-4" />
          {label}
        </button>
      ))}
    </div>
  );
}

interface Crowd {
  places: Place[];
  /** Whoever fits the filters. */
  people: LocatedBracelet[];
}

const setUpMap = (
  <Button asChild>
    <Link to="/settings#map">Set up the map</Link>
  </Button>
);

/** One way of showing the crowd: on the map, and as a ranking next to it. */
interface Shown extends Pick<MapSceneProps, "pins" | "layer" | "onPoint"> {
  legend: ReactNode;
  ranking?: { title: string; description: string; bars: ReactNode };
}

/** What the pointer is on. The flow map then only shows the routes that have to do with it. */
type Focus = { on: "place"; id: number } | { on: "route"; id: string };

const keyOf = ({ from, to }: Route) => `${from.id}-${to.id}`;

function showHeat({ places, people }: Crowd): Shown {
  const counts = new Map<number, number>();
  for (const { placeId } of people) {
    if (placeId !== undefined) counts.set(placeId, (counts.get(placeId) ?? 0) + 1);
  }
  const located = places.reduce((sum, { id }) => sum + (counts.get(id) ?? 0), 0);
  const points = places.map((place) => ({ ...place, heat: counts.get(place.id) ?? 0 }));
  return {
    pins: points.map(({ heat, ...place }) => ({
      ...place,
      value: heat.toLocaleString("en"),
      detail: `${percent.format(located === 0 ? 0 : heat / located)} of people on the map`,
    })),
    layer: { show: "heat", heats: points.map(({ id, heat }) => [id, heat]) },
    legend: <HeatLegend less="Fewer people" more="More" />,
    ranking: {
      title: "Busiest places",
      description: `${located.toLocaleString("en")} of ${people.length.toLocaleString("en")} bracelets are near a place right now.`,
      bars: (
        <BarList
          bars={points
            .map(({ id, name, heat }) => ({ id, label: name, value: heat }))
            .sort((a, b) => b.value - a.value || a.label.localeCompare(b.label))}
          total={located}
        />
      ),
    },
  };
}

function showFlow({ places }: Crowd, routes: Route[], focus: Focus | null, onFocus: (focus: Focus | null) => void): Shown {
  const trips = routes.reduce((sum, route) => sum + route.trips, 0);
  const near = routes.filter((route) =>
    focus === null || (focus.on === "route" ? keyOf(route) === focus.id : route.from.id === focus.id || route.to.id === focus.id),
  );
  const tally = (end: "from" | "to", id: number) =>
    routes.reduce((sum, route) => sum + (route[end].id === id ? route.trips : 0), 0).toLocaleString("en");
  return {
    pins: places.map((place) => ({ ...place, detail: `${tally("to", place.id)} arrived, ${tally("from", place.id)} left` })),
    layer: { show: "flow", trips: near.map(({ from, to, trips }) => ({ from: from.id, to: to.id, trips })) },
    onPoint: (id) => onFocus(id === undefined ? null : { on: "place", id }),
    legend: <FlowLegend />,
    ranking: trips === 0 ? undefined : {
      title: "Busiest routes",
      description: `${trips === 1 ? "1 trip" : `${trips.toLocaleString("en")} trips`} from one place to the next so far.`,
      bars: (
        <BarList
          stacked
          limit={10}
          bars={routes.map((route) => ({ id: keyOf(route), label: `${route.from.name} → ${route.to.name}`, value: route.trips }))}
          total={trips}
          onPoint={(bar) => onFocus(bar ? { on: "route", id: String(bar.id) } : null)}
        />
      ),
    },
  };
}

/** The map as big as the window allows, and everything else in the room that's left. */
function Panels({ map, content, ranking, children }: {
  map: FestivalMap | null;
  content: ReactNode;
  ranking: Shown["ranking"];
  children: ReactNode;
}) {
  return (
    <div className="grid gap-8" style={{ gridTemplateColumns: `minmax(0, ${mapWidth(map, AROUND)}) minmax(20rem, 1fr)` }}>
      <div>{content}</div>
      <div className="relative">
        <div className="absolute inset-0 flex flex-col gap-6">
          {ranking && (
            <section aria-labelledby="ranking" className="flex min-h-0 flex-col">
              <h2 id="ranking" className="text-xl font-extrabold tracking-tight [font-stretch:120%]">
                {ranking.title}
              </h2>
              <p className="mt-1 mb-4 text-sm text-muted-foreground">{ranking.description}</p>
              <div className="-mr-3 min-h-0 overflow-y-auto pr-3">{ranking.bars}</div>
            </section>
          )}
          {children}
        </div>
      </div>
    </div>
  );
}

const loadingRoutes: Shown["ranking"] = {
  title: "Busiest routes",
  description: "Trips from one place to the next.",
  bars: (
    <Loading>
      <BarListSkeleton />
    </Loading>
  ),
};

function CrowdMapSkeleton() {
  return (
    <Loading>
      <div className="mb-4 flex gap-2">
        <Skeleton className="h-9 w-52" />
        <FiltersSkeleton />
      </div>
      <div className="grid gap-8" style={{ gridTemplateColumns: `minmax(0, ${mapWidth(null, AROUND)}) minmax(20rem, 1fr)` }}>
        <SceneSkeleton around={AROUND} />
        <div>
          <Skeleton className="h-6 w-40" />
          <Skeleton className="mt-2.5 mb-5 h-3.5 w-64" />
          <BarListSkeleton />
        </div>
      </div>
    </Loading>
  );
}

const loadNothing = () => Promise.resolve(null);

/** Why there's nothing to show on the map, if so. */
function nothingToShow(view: View, { people }: Crowd, everyone: number, paths: Loadable<Path[] | null>, routes: Route[]): ReactNode {
  if (people.length === 0 && everyone > 0) {
    return <EmptyState icon={SearchX} title="Nobody matches" description="No bracelet belongs to someone who fits all of these filters." />;
  }
  if (view === "heat" || paths.status === "loading") return null;
  if (paths.status === "error") {
    return <EmptyState icon={TriangleAlert} title="Couldn't load the paths" description="The API didn't answer. This page tries again every 30 seconds." />;
  }
  return !paths.data || routes.length > 0 ? null : (
    <EmptyState icon={Footprints} title="No trips yet" description="A line shows up once someone has been at two places on the map." />
  );
}

/** The festival map with its filters, as a heatmap or a flow map. Children go under the ranking next to it. */
export function CrowdMap({ bracelets, places, children }: {
  bracelets: Loadable<LocatedBracelet[]>;
  places: Loadable<Place[]>;
  children: ReactNode;
}) {
  const map = useFestivalMap().state;
  const [filter, setFilter] = useState(noFilter);
  const [view, setView] = useState<View>("heat");
  const [focus, setFocus] = useState<Focus | null>(null);
  const paths = useApi<Path[] | null>(view === "flow" ? loadPaths : loadNothing);

  if (bracelets.status === "error" || places.status === "error" || map.status === "error") {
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
  if (bracelets.status === "loading" || places.status === "loading" || map.status === "loading") return <CrowdMapSkeleton />;

  if (!map.data && places.data.length === 0) {
    return (
      <Card>
        <EmptyState
          icon={MapIcon}
          title="Start with your festival's map"
          description="Upload it and mark the places on it. The crowd shows up here once basestations hear bracelets."
        >
          <div className="mt-3">{setUpMap}</div>
        </EmptyState>
      </Card>
    );
  }

  const year = new Date().getFullYear();
  const everyone = bracelets.data.map((located) => ({ located, segment: toSegment(located.bracelet.demographics, 1, year) }));
  const people = everyone.filter(({ segment }) => matches(filter, segment)).map(({ located }) => located);
  const crowd = { places: places.data, people };
  const chosen = new Set(people.map(({ bracelet }) => bracelet.id));
  const routes =
    paths.status === "ready" && paths.data ? toRoutes(paths.data.filter(({ bracelet }) => chosen.has(bracelet)), places.data) : [];
  const { legend, ranking, ...scene } = view === "flow" ? showFlow(crowd, routes, focus, setFocus) : showHeat(crowd);
  const isWaiting = view === "flow" && (paths.status === "loading" || (paths.status === "ready" && !paths.data));
  const nothing = nothingToShow(view, crowd, everyone.length, paths, routes);

  return (
    <>
      <div className="mb-4 flex flex-wrap gap-2">
        <ViewToggle view={view} onChange={setView} />
        <DemographicFilters
          filter={filter}
          countries={rankedBars(everyone.map(({ segment }) => segment), "country").map((bar) => bar.label)}
          onChange={setFilter}
        />
        {!map.data && <div className="ml-auto">{setUpMap}</div>}
      </div>
      <Panels
        map={map.data}
        ranking={nothing ? undefined : isWaiting ? loadingRoutes : ranking}
        content={
          nothing ?? (
            <MapView map={map.data} around={AROUND} people={chosen} {...scene}>
              {legend}
            </MapView>
          )
        }
      >
        {children}
      </Panels>
    </>
  );
}
