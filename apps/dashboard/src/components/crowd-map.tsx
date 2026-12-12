import { useState, type ReactNode } from "react";
import { Flame, Map as MapIcon, Route as RouteIcon, TriangleAlert } from "lucide-react";
import { Link, useLocation, useNavigate } from "react-router";
import type { Place } from "@evd/sdk";
import { BarList } from "@/components/charts";
import { DemographicFilters, matches, noFilter, type DemographicFilter } from "@/components/demographic-filters";
import { EmptyState } from "@/components/empty-state";
import type { MapSceneProps } from "@/components/map-scene";
import { FlowLegend, HeatLegend, mapWidth, MapView, SceneSkeleton } from "@/components/map-view";
import { BarListSkeleton, FiltersSkeleton } from "@/components/skeletons";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";
import { Loading, Skeleton } from "@/components/ui/skeleton";
import { rankedBars, toSegment } from "@/lib/audience";
import { useFestivalMap, type FestivalMap } from "@/lib/festival-map";
import { placeUrl } from "@/lib/insights-view";
import type { LocatedBracelet } from "@/lib/locations";
import { toRoutes, type Route, type Trail } from "@/lib/routes";
import { mapLoaded, type Loadable } from "@/lib/use-api";
import { cn } from "@/lib/utils";

const percent = new Intl.NumberFormat("en", { style: "percent", maximumFractionDigits: 0 });

const VIEWS = [
  { view: "heat", label: "Heatmap", icon: Flame },
  { view: "flow", label: "Flow map", icon: RouteIcon },
] as const;

type View = (typeof VIEWS)[number]["view"];

/** What the map shows, and of whom. */
export interface MapChoice {
  view: View;
  filter: DemographicFilter;
}

/** Starts with what came along with the link to this page, so that the map looks the same on the next one. */
export function useMapChoice() {
  const { state } = useLocation() as { state: MapChoice | null };
  return useState<MapChoice>(state ?? { view: "heat", filter: noFilter });
}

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

const setUpMap = (
  <Button asChild>
    <Link to="/settings#map">Set up the map</Link>
  </Button>
);

/** Says which time the numbers are about. */
export interface Wording {
  near: (near: string, all: string) => string;
  /** After "12 trips from one place to the next". */
  trips: string;
  /** For when there are no bracelets at all. */
  nobody: string;
}

interface Ranking {
  title: string;
  description: string;
  bars?: ReactNode;
}

/** One way of showing the crowd: on the map, and as a ranking next to it. */
interface Shown extends Pick<MapSceneProps, "pins" | "layer" | "onPoint"> {
  legend: ReactNode;
  ranking: Ranking;
}

/** What the pointer is on. The flow map then only shows the routes that have to do with it. */
type Focus = { on: "place"; id: number } | { on: "route"; id: string };

const keyOf = ({ from, to }: Route) => `${from.id}-${to.id}`;

/** The ranking, or why there is none. The map is there either way. */
function rankingOf<T>(title: string, loadable: Loadable<T>, rank: (data: T) => Omit<Ranking, "title">): Ranking {
  switch (loadable.status) {
    case "loading":
      return { title, description: "Loading…", bars: <Loading><BarListSkeleton /></Loading> };
    case "error":
      return { title, description: "Couldn't load this. The page tries again every 30 seconds." };
    case "ready":
      return { title, ...rank(loadable.data) };
  }
}

function showHeat(places: Place[], people: Loadable<LocatedBracelet[]>, wording: Wording, open: (place: number) => void): Shown {
  const isKnown = people.status === "ready";
  const counts = new Map<number, number>();
  for (const { placeId } of isKnown ? people.data : []) {
    if (placeId !== undefined) counts.set(placeId, (counts.get(placeId) ?? 0) + 1);
  }
  const located = places.reduce((sum, { id }) => sum + (counts.get(id) ?? 0), 0);
  const points = places.map((place) => ({ ...place, heat: counts.get(place.id) ?? 0 }));
  return {
    pins: points.map(({ heat, ...place }) => ({
      ...place,
      value: isKnown ? heat.toLocaleString("en") : undefined,
      detail: isKnown ? `${percent.format(located === 0 ? 0 : heat / located)} of people on the map` : "",
    })),
    layer: { show: "heat", heats: points.map(({ id, heat }) => [id, heat]) },
    legend: <HeatLegend less="Fewer people" more="More" />,
    ranking: rankingOf("Busiest places", people, ({ length }) => ({
      description: `${wording.near(located.toLocaleString("en"), length.toLocaleString("en"))} Pick a place to see who goes there.`,
      bars: (
        <BarList
          bars={points
            .map(({ id, name, heat }) => ({ id, label: name, value: heat }))
            .sort((a, b) => b.value - a.value || a.label.localeCompare(b.label))}
          total={located}
          onPick={({ id }) => open(Number(id))}
        />
      ),
    })),
  };
}

function showFlow(
  places: Place[],
  loaded: Loadable<Route[]>,
  wording: Wording,
  focus: Focus | null,
  onFocus: (focus: Focus | null) => void,
  open: (place: number) => void,
): Shown {
  const routes = loaded.status === "ready" ? loaded.data : [];
  const trips = routes.reduce((sum, route) => sum + route.trips, 0);
  const near = routes.filter((route) =>
    focus === null || (focus.on === "route" ? keyOf(route) === focus.id : route.from.id === focus.id || route.to.id === focus.id),
  );
  const tally = (end: "from" | "to", id: number) =>
    routes.reduce((sum, route) => sum + (route[end].id === id ? route.trips : 0), 0).toLocaleString("en");
  return {
    pins: places.map((place) => ({
      ...place,
      detail: loaded.status === "ready" ? `${tally("to", place.id)} arrived, ${tally("from", place.id)} left` : "",
    })),
    layer: { show: "flow", trips: near.map(({ from, to, trips }) => ({ from: from.id, to: to.id, trips })) },
    onPoint: (id) => onFocus(id === undefined ? null : { on: "place", id }),
    legend: <FlowLegend />,
    ranking: rankingOf("Busiest routes", loaded, () => ({
      description: `${trips === 0 ? "No trips" : trips === 1 ? "1 trip" : `${trips.toLocaleString("en")} trips`} from one place to the next ${wording.trips}.`,
      bars: (
        <BarList
          stacked
          limit={10}
          bars={routes.map((route) => ({ id: keyOf(route), label: `${route.from.name} → ${route.to.name}`, value: route.trips }))}
          total={trips}
          onPoint={(bar) => onFocus(bar ? { on: "route", id: String(bar.id) } : null)}
          onPick={({ id }) => {
            const route = routes.find((route) => keyOf(route) === id);
            if (route) open(route.from.id);
          }}
        />
      ),
    })),
  };
}

/** The map as big as the window allows, and everything else in the room that's left. */
function Panels({ map, around, content, ranking, children }: {
  map: FestivalMap | null;
  around: string;
  content: ReactNode;
  ranking: Ranking;
  children?: ReactNode;
}) {
  return (
    <div className="grid gap-8" style={{ gridTemplateColumns: `minmax(0, ${mapWidth(map, around)}) minmax(20rem, 1fr)` }}>
      <div>{content}</div>
      <div className="relative">
        <div className="absolute inset-0 flex flex-col gap-6">
          <section aria-labelledby="ranking" className="flex min-h-0 flex-col">
            <h2 id="ranking" className="text-xl font-extrabold tracking-tight [font-stretch:120%]">
              {ranking.title}
            </h2>
            <p className="mt-1 mb-4 text-sm text-muted-foreground">{ranking.description}</p>
            <div className="-mr-3 min-h-0 overflow-y-auto pr-3">{ranking.bars}</div>
          </section>
          {children}
        </div>
      </div>
    </div>
  );
}

export function CrowdMapSkeleton({ around, above }: { around: string; above?: ReactNode }) {
  return (
    <>
      <Loading className="mb-4 flex gap-2">
        <Skeleton className="h-9 w-52" />
        <FiltersSkeleton />
      </Loading>
      {above}
      <Loading>
        <div className="grid gap-8" style={{ gridTemplateColumns: `minmax(0, ${mapWidth(null, around)}) minmax(20rem, 1fr)` }}>
          <SceneSkeleton around={around} />
          <div>
            <Skeleton className="h-6 w-40" />
            <Skeleton className="mt-2.5 mb-5 h-3.5 w-64" />
            <BarListSkeleton />
          </div>
        </div>
      </Loading>
    </>
  );
}

/** The festival map with its filters, as a heatmap or a flow map. It is there even when there's nobody to show on it. */
export function CrowdMap({ choice, onChoose, bracelets, trails, places, wording, around, isLive = false, tools, above, children }: {
  choice: MapChoice;
  onChoose: (choice: MapChoice) => void;
  /** Where everyone is, for the heatmap. */
  bracelets: Loadable<LocatedBracelet[]>;
  /** Where everyone went, for the flow map. */
  trails: Loadable<Trail[]>;
  places: Loadable<Place[]>;
  wording: Wording;
  /** The height of everything between the header and the map, and below the map, so that the whole page fits the window. */
  around: string;
  /** Whether people who go to another place right now walk there on the map. */
  isLive?: boolean;
  /** Goes to the right of the filters. */
  tools?: ReactNode;
  /** Goes between the filters and the map. */
  above?: ReactNode;
  /** Goes under the ranking next to the map. */
  children?: ReactNode;
}) {
  const map = useFestivalMap().state;
  const [focus, setFocus] = useState<Focus | null>(null);
  const navigate = useNavigate();
  const { view, filter } = choice;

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
  if (places.status === "loading" || map.status === "loading") return <CrowdMapSkeleton around={around} above={above} />;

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
  const everyone = (bracelets.status === "ready" ? bracelets.data : []).map((located) => ({
    located,
    segment: toSegment(located.bracelet.demographics, 1, year),
  }));
  const people = everyone.filter(({ segment }) => matches(filter, segment)).map(({ located }) => located);
  const chosen = new Set(people.map(({ bracelet }) => bracelet.id));
  const routes = bracelets.status === "ready"
    ? mapLoaded(trails, (all) => toRoutes(all.filter(({ bracelet }) => chosen.has(bracelet)), places.data))
    : bracelets;
  const open = (place: number) => navigate(placeUrl(place));
  const { legend, ranking, ...scene } =
    view === "flow"
      ? showFlow(places.data, routes, wording, focus, setFocus, open)
      : showHeat(places.data, mapLoaded(bracelets, () => people), wording, open);
  const nobody =
    bracelets.status !== "ready" || people.length > 0 ? undefined : everyone.length > 0 ? "Nobody fits these filters." : wording.nobody;

  return (
    <>
      <div className="mb-4 flex flex-wrap gap-2">
        <ViewToggle view={view} onChange={(view) => onChoose({ view, filter })} />
        <DemographicFilters
          filter={filter}
          countries={rankedBars(everyone.map(({ segment }) => segment), "country").map((bar) => bar.label)}
          onChange={(filter) => onChoose({ view, filter })}
        />
        <div className="ml-auto flex gap-2">
          {!map.data && setUpMap}
          {tools}
        </div>
      </div>
      {above}
      <Panels
        map={map.data}
        around={around}
        ranking={nobody ? { ...ranking, description: nobody } : ranking}
        content={
          <MapView map={map.data} around={around} people={isLive ? chosen : undefined} {...scene}>
            {legend}
          </MapView>
        }
      >
        {children}
      </Panels>
    </>
  );
}
