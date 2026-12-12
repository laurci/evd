import { useState, type ReactNode } from "react";
import { Flame, Footprints, Map as MapIcon, Route as RouteIcon, SearchX, TriangleAlert } from "lucide-react";
import { Link } from "react-router";
import type { Place } from "@evd/sdk";
import { BarList } from "@/components/charts";
import { DemographicFilters, matches, noFilter } from "@/components/demographic-filters";
import { EmptyState } from "@/components/empty-state";
import { mapWidth } from "@/components/festival-map";
import { FlowMap } from "@/components/flow-map";
import { Heatmap } from "@/components/heatmap";
import { BarListSkeleton, FiltersSkeleton, MapSkeleton } from "@/components/skeletons";
import { Walkers } from "@/components/walkers";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";
import { Loading, Skeleton } from "@/components/ui/skeleton";
import { rankedBars, toSegment } from "@/lib/audience";
import { useFestivalMap, type FestivalMap } from "@/lib/festival-map";
import type { LocatedBracelet } from "@/lib/locations";
import { loadPaths, toRoutes } from "@/lib/routes";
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
  map: FestivalMap | null;
  places: Place[];
  /** Whoever fits the filters. */
  people: LocatedBracelet[];
}

const setUpMap = (
  <Button asChild>
    <Link to="/settings#map">Set up the map</Link>
  </Button>
);

/** One way of showing the crowd: the map, and the ranking next to it. */
interface Shown {
  content: ReactNode;
  ranking?: { title: string; description: string; bars: ReactNode };
}

function showHeat({ map, places, people }: Crowd): Shown {
  const counts = new Map<number, number>();
  for (const { placeId } of people) {
    if (placeId !== undefined) counts.set(placeId, (counts.get(placeId) ?? 0) + 1);
  }
  const located = places.reduce((sum, { id }) => sum + (counts.get(id) ?? 0), 0);
  const points = places.map((place) => {
    const heat = counts.get(place.id) ?? 0;
    return {
      ...place,
      heat,
      value: heat.toLocaleString("en"),
      detail: `${percent.format(located === 0 ? 0 : heat / located)} of people on the map`,
    };
  });
  return {
    content: (
      <Heatmap map={map} points={points} legend={["Fewer people", "More"]} around={AROUND}>
        <Walkers places={places} people={new Set(people.map(({ bracelet }) => bracelet.id))} />
      </Heatmap>
    ),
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

function showFlow({ map, places, people }: Crowd, paths: Awaited<ReturnType<typeof loadPaths>>): Shown {
  const chosen = new Set(people.map(({ bracelet }) => bracelet.id));
  const routes = toRoutes(paths.filter(({ bracelet }) => chosen.has(bracelet)), places);
  const trips = routes.reduce((sum, route) => sum + route.trips, 0);
  if (trips === 0) {
    return {
      content: <EmptyState icon={Footprints} title="No trips yet" description="A line shows up once someone has been at two places on the map." />,
    };
  }
  return {
    content: <FlowMap map={map} places={places} routes={routes} around={AROUND} />,
    ranking: {
      title: "Busiest routes",
      description: `${trips === 1 ? "1 trip" : `${trips.toLocaleString("en")} trips`} from one place to the next so far.`,
      bars: (
        <BarList
          stacked
          limit={10}
          bars={routes.map(({ from, to, trips }) => ({ id: `${from.id}-${to.id}`, label: `${from.name} → ${to.name}`, value: trips }))}
          total={trips}
        />
      ),
    },
  };
}

/** The map as big as the window allows, and everything else in the room that's left. */
function Panels({ map, shown, children }: { map: FestivalMap | null; shown: Shown; children: ReactNode }) {
  return (
    <div className="grid gap-8" style={{ gridTemplateColumns: `minmax(0, ${mapWidth(map, AROUND)}) minmax(20rem, 1fr)` }}>
      <div>{shown.content}</div>
      <div className="relative">
        <div className="absolute inset-0 flex flex-col gap-6">
          {shown.ranking && (
            <section aria-labelledby="ranking" className="flex min-h-0 flex-col">
              <h2 id="ranking" className="text-xl font-extrabold tracking-tight [font-stretch:120%]">
                {shown.ranking.title}
              </h2>
              <p className="mt-1 mb-4 text-sm text-muted-foreground">{shown.ranking.description}</p>
              <div className="-mr-3 min-h-0 overflow-y-auto pr-3">{shown.ranking.bars}</div>
            </section>
          )}
          {children}
        </div>
      </div>
    </div>
  );
}

const loading: Shown = {
  content: (
    <Loading>
      <MapSkeleton around={AROUND} />
    </Loading>
  ),
  ranking: { title: "Busiest routes", description: "Trips from one place to the next.", bars: <BarListSkeleton /> },
};

function CrowdMapSkeleton() {
  return (
    <Loading>
      <div className="mb-4 flex gap-2">
        <Skeleton className="h-9 w-52" />
        <FiltersSkeleton />
      </div>
      <div className="grid gap-8" style={{ gridTemplateColumns: `minmax(0, ${mapWidth(null, AROUND)}) minmax(20rem, 1fr)` }}>
        <MapSkeleton around={AROUND} />
        <div>
          <Skeleton className="h-6 w-40" />
          <Skeleton className="mt-2.5 mb-5 h-3.5 w-64" />
          <BarListSkeleton />
        </div>
      </div>
    </Loading>
  );
}

function Flow({ crowd, children }: { crowd: Crowd; children: ReactNode }) {
  const paths = useApi(loadPaths);
  const failed = {
    content: (
      <EmptyState icon={TriangleAlert} title="Couldn't load the paths" description="The API didn't answer. This page tries again every 30 seconds." />
    ),
  };
  const shown = paths.status === "ready" ? showFlow(crowd, paths.data) : paths.status === "loading" ? loading : failed;
  return (
    <Panels map={crowd.map} shown={shown}>
      {children}
    </Panels>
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
  const crowd = { map: map.data, places: places.data, people };
  const nobody: Shown = {
    content: <EmptyState icon={SearchX} title="Nobody matches" description="No bracelet belongs to someone who fits all of these filters." />,
  };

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
      {people.length === 0 && everyone.length > 0 ? (
        <Panels map={map.data} shown={nobody}>
          {children}
        </Panels>
      ) : view === "flow" ? (
        <Flow crowd={crowd}>{children}</Flow>
      ) : (
        <Panels map={map.data} shown={showHeat(crowd)}>
          {children}
        </Panels>
      )}
    </>
  );
}
