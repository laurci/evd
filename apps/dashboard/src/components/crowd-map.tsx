import { useState, type ReactNode } from "react";
import { Flame, Footprints, Map as MapIcon, Pencil, Route as RouteIcon, SearchX, TriangleAlert } from "lucide-react";
import { Link } from "react-router";
import type { Place } from "@evd/sdk";
import { BarList } from "@/components/charts";
import { DemographicFilters, matches, noFilter } from "@/components/demographic-filters";
import { EmptyState } from "@/components/empty-state";
import { FlowMap } from "@/components/flow-map";
import { Heatmap } from "@/components/heatmap";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { rankedBars, toSegment } from "@/lib/audience";
import { loadMap, type FestivalMap } from "@/lib/festival-map";
import type { LocatedBracelet } from "@/lib/locations";
import { loadPaths, toRoutes } from "@/lib/routes";
import { useApi, useReloadable, type Loadable } from "@/lib/use-api";
import { cn } from "@/lib/utils";

const percent = new Intl.NumberFormat("en", { style: "percent", maximumFractionDigits: 0 });

/** Everything above and below the map on the Overview, so the whole page fits the window. */
const AROUND = "27.5rem";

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

/** One way of showing the crowd: what goes in the map's card, and in the ranking next to it. */
interface Shown {
  title: string;
  description: string;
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
    title: "Crowd heatmap",
    description: `Right now: ${located.toLocaleString("en")} of ${people.length.toLocaleString("en")} bracelets are near a place on the map.`,
    content: <Heatmap map={map} points={points} legend={["Fewer people", "More"]} around={AROUND} />,
    ranking: {
      title: "Busiest places",
      description: "People nearest to each one.",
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
  const title = "Flow map";
  if (trips === 0) {
    return {
      title,
      description: "Where people go from each place.",
      content: <EmptyState icon={Footprints} title="No trips yet" description="A line shows up once someone has been at two places on the map." />,
    };
  }
  return {
    title,
    description: `So far: ${trips === 1 ? "1 trip" : `${trips.toLocaleString("en")} trips`} from one place to the next.`,
    content: <FlowMap map={map} places={places} routes={routes} around={AROUND} />,
    ranking: {
      title: "Busiest routes",
      description: "Trips from one place to the next.",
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

function Panels({ shown, controls, children }: { shown: Shown; controls: ReactNode; children: ReactNode }) {
  return (
    <div className="grid items-start gap-3 xl:grid-cols-[1fr_20rem] xl:items-stretch">
      <Card>
        <CardHeader className="flex flex-row flex-wrap items-center justify-between gap-3">
          <div className="min-w-0">
            <CardTitle>{shown.title}</CardTitle>
            <CardDescription className="mt-1">{shown.description}</CardDescription>
          </div>
          {controls}
        </CardHeader>
        <CardContent>{shown.content}</CardContent>
      </Card>
      <div className="xl:relative">
        <div className="flex flex-col gap-3 xl:absolute xl:inset-0">
          {shown.ranking && (
            <Card className="min-h-0">
              <CardHeader>
                <CardTitle>{shown.ranking.title}</CardTitle>
                <CardDescription>{shown.ranking.description}</CardDescription>
              </CardHeader>
              <CardContent className="min-h-0 overflow-y-auto">{shown.ranking.bars}</CardContent>
            </Card>
          )}
          {children}
        </div>
      </div>
    </div>
  );
}

function Flow({ crowd, controls, children }: { crowd: Crowd; controls: ReactNode; children: ReactNode }) {
  const paths = useApi(loadPaths);
  const unloaded = {
    title: "Flow map",
    description: "Where people go from each place.",
    content:
      paths.status === "error" ? (
        <EmptyState icon={TriangleAlert} title="Couldn't load the paths" description="The API didn't answer. This page tries again every 30 seconds." />
      ) : null,
  };
  return (
    <Panels shown={paths.status === "ready" ? showFlow(crowd, paths.data) : unloaded} controls={controls}>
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
  const map = useReloadable(loadMap, "until-loaded").state;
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
  if (bracelets.status === "loading" || places.status === "loading" || map.status === "loading") return null;

  if (!map.data && places.data.length === 0) {
    return (
      <Card>
        <EmptyState
          icon={MapIcon}
          title="Start with your festival's map"
          description="Upload it and mark the places on it. The crowd shows up here once basestations hear bracelets."
        >
          <Button asChild className="mt-3">
            <Link to="/map">Set up the map</Link>
          </Button>
        </EmptyState>
      </Card>
    );
  }

  const year = new Date().getFullYear();
  const everyone = bracelets.data.map((located) => ({ located, segment: toSegment(located.bracelet.demographics, 1, year) }));
  const people = everyone.filter(({ segment }) => matches(filter, segment)).map(({ located }) => located);
  const crowd = { map: map.data, places: places.data, people };
  const controls = (
    <div className="flex flex-wrap gap-2">
      <ViewToggle view={view} onChange={setView} />
      <Button variant="outline" asChild>
        <Link to="/map">
          <Pencil aria-hidden /> Edit map
        </Link>
      </Button>
    </div>
  );
  const nobody: Shown = {
    title: view === "heat" ? "Crowd heatmap" : "Flow map",
    description: "Nobody fits these filters.",
    content: <EmptyState icon={SearchX} title="Nobody matches" description="No bracelet belongs to someone who fits all of these filters." />,
  };

  return (
    <>
      <DemographicFilters
        filter={filter}
        countries={rankedBars(everyone.map(({ segment }) => segment), "country").map((bar) => bar.label)}
        onChange={setFilter}
      />
      {people.length === 0 && everyone.length > 0 ? (
        <Panels shown={nobody} controls={controls}>
          {children}
        </Panels>
      ) : view === "flow" ? (
        <Flow crowd={crowd} controls={controls}>
          {children}
        </Flow>
      ) : (
        <Panels shown={showHeat(crowd)} controls={controls}>
          {children}
        </Panels>
      )}
    </>
  );
}
