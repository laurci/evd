import { CircleCheck, CircleSlash, History as HistoryIcon } from "lucide-react";
import { Link } from "react-router";
import { Subject } from "@evd/sdk";
import { CrowdMap, useMapChoice } from "@/components/crowd-map";
import { ReadingsOfLastMinute } from "@/components/readings";
import { Stat, Stats } from "@/components/stats";
import { Button } from "@/components/ui/button";
import type { Crowd } from "@/lib/api";
import { isPaired } from "@/lib/bracelets";
import { useLiveEvents } from "@/lib/events";
import { useFestivals } from "@/lib/festivals";
import { placeUrl } from "@/lib/insights-view";
import { useLocatedBracelets } from "@/lib/locations";
import { loadEveryPlace, type Station } from "@/lib/places";
import { loadPaths } from "@/lib/routes";
import { useApi, type Loadable } from "@/lib/use-api";
import { cn } from "@/lib/utils";

const loadNoPaths = () => Promise.resolve([]);

const loadAccounts = ({ api, festivalId }: Crowd) => api.attendees.audience({ festivalId }).then((r) => r.accounts);

/** For a `Stat`, which shows a skeleton for undefined. */
function figure<T>(loadable: Loadable<T>, text: (data: T) => string): string | undefined {
  switch (loadable.status) {
    case "loading":
      return undefined;
    case "ready":
      return text(loadable.data);
    case "error":
      return "–";
  }
}

/** One that isn't on the map yet leads to where it can be put there. */
function Basestations({ stations, isOnMap }: { stations: Station[]; isOnMap: (id: number) => boolean }) {
  return (
    <section aria-labelledby="basestations">
      <h2 id="basestations" className="text-sm font-medium">
        Basestations
      </h2>
      {stations.length === 0 ? (
        <p className="mt-1 text-sm text-muted-foreground">None yet. Each one appears here once it connects.</p>
      ) : (
        <ul className="mt-2.5 flex flex-wrap gap-x-5 gap-y-1.5 text-sm">
          {[...stations]
            .sort((a, b) => Number(a.online) - Number(b.online))
            .map(({ id, name, online }) => (
              <li key={id}>
                <Link
                  to={isOnMap(id) ? placeUrl(id) : "/settings#map"}
                  className={cn(
                    "flex items-center gap-1.5 rounded-sm outline-none transition-colors hover:text-primary focus-visible:ring-2 focus-visible:ring-ring",
                    !online && "text-muted-foreground",
                  )}
                >
                  {online ? <CircleCheck aria-hidden className="size-3.5 text-success" /> : <CircleSlash aria-hidden className="size-3.5" />}
                  {name}
                  <span className={cn(online && "sr-only")}>{online ? "online" : "offline"}</span>
                </Link>
              </li>
            ))}
        </ul>
      )}
    </section>
  );
}

export function Overview() {
  const { placeOnline } = useLiveEvents();
  const { current } = useFestivals();
  const bracelets = useLocatedBracelets();
  const unpaired = bracelets.status === "ready" ? bracelets.data.filter((b) => !isPaired(b.bracelet)).length : 0;
  const accounts = useApi(loadAccounts, Subject.ATTENDEES);
  const loaded = useApi(loadEveryPlace, Subject.PLACES);
  const [choice, setChoice] = useMapChoice();
  const trails = useApi(choice.view === "flow" ? loadPaths : loadNoPaths);

  const everywhere = loaded.status === "ready" ? loaded.data : [];
  const onMap = everywhere
    .filter((place) => place.festivalId === current.id)
    .map((place) => ({ ...place, online: placeOnline.get(place.id) ?? place.online }));
  const places: typeof loaded = loaded.status === "ready" ? { status: "ready", data: onMap } : loaded;
  const known = new Set(everywhere.map(({ id }) => id));
  const stations: Station[] = [
    ...onMap,
    ...[...placeOnline].filter(([id]) => !known.has(id)).map(([id, online]) => ({ id, name: `Place ${id}`, online })),
  ];

  return (
    <>
      <h1 className="sr-only">Overview</h1>
      <div className="mb-8 flex">
        <Stats className="mb-0 grid-cols-[repeat(3,auto)]">
          <Stat label="Sign-ups" value={figure(accounts, (n) => n.toLocaleString("en"))} hint="accounts in the app" to="/audience" />
          <Stat
            label="Bracelets"
            value={figure(bracelets, (all) => (all.length - unpaired).toLocaleString("en"))}
            hint={unpaired ? `paired, ${unpaired.toLocaleString("en")} more not yet` : "paired to an attendee"}
            to="/users"
          />
          <Stat label="Basestations" value={figure(places, () => `${stations.filter((s) => s.online).length}/${stations.length}`)} hint="online" to="/settings#map" />
        </Stats>
        <ReadingsOfLastMinute />
      </div>
      <CrowdMap
        choice={choice}
        onChoose={setChoice}
        bracelets={bracelets}
        trails={trails}
        places={places}
        wording={{
          near: (near, all) => `${near} of ${all} bracelets are near a place right now.`,
          trips: "so far",
          nobody: "No basestation has heard a bracelet yet.",
        }}
        around="18rem"
        isLive
        tools={
          <Button asChild variant="outline">
            <Link to="/history" state={choice}>
              <HistoryIcon aria-hidden /> History
            </Link>
          </Button>
        }
      >
        <Basestations stations={stations} isOnMap={(id) => onMap.some((place) => place.id === id)} />
      </CrowdMap>
    </>
  );
}
