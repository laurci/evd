import { useEffect, useState } from "react";
import { CircleCheck, CircleSlash, RadioTower } from "lucide-react";
import { CrowdMap } from "@/components/crowd-map";
import { EmptyState } from "@/components/empty-state";
import { StatTile } from "@/components/stat-tile";
import { Card, CardContent, CardHeader, CardTitle } from "@/components/ui/card";
import { api } from "@/lib/api";
import { isPaired } from "@/lib/bracelets";
import { useLiveEvents } from "@/lib/events";
import { useFestivals } from "@/lib/festivals";
import { useLocatedBracelets } from "@/lib/locations";
import { loadPlaces, type Station } from "@/lib/places";
import { useApi, type Loadable } from "@/lib/use-api";

const loadAccounts = () => api.attendees.audience({}).then((r) => r.accounts);

function useNow(intervalMs: number) {
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    const id = setInterval(() => setNow(Date.now()), intervalMs);
    return () => clearInterval(id);
  }, [intervalMs]);
  return now;
}

function count(loadable: Loadable<number>): string {
  return loadable.status === "ready" ? loadable.data.toLocaleString("en") : "–";
}

function Basestations({ stations }: { stations: Station[] }) {
  return (
    <Card className="min-h-0">
      <CardHeader>
        <CardTitle>Basestations</CardTitle>
      </CardHeader>
      {stations.length === 0 ? (
        <EmptyState icon={RadioTower} title="No basestations" description="Each one appears here once it connects." />
      ) : (
        <CardContent
          tabIndex={0}
          className="min-h-0 overflow-y-auto outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-inset"
        >
          <ul className="divide-y text-sm">
            {stations.map(({ id, name, online }) => (
              <li key={id} className="flex items-center justify-between gap-3 py-2">
                <span className="truncate">{name}</span>
                <span className="flex items-center gap-1.5 text-muted-foreground">
                  {online ? <CircleCheck aria-hidden className="size-4 text-success" /> : <CircleSlash aria-hidden className="size-4" />}
                  {online ? "Online" : "Offline"}
                </span>
              </li>
            ))}
          </ul>
        </CardContent>
      )}
    </Card>
  );
}

export function Overview() {
  const { arrivals, placeOnline } = useLiveEvents();
  const { current } = useFestivals();
  const now = useNow(5_000);
  const bracelets = useLocatedBracelets();
  const paired = bracelets.status === "ready" ? bracelets.data.filter((b) => isPaired(b.bracelet)).length : null;
  const unpaired = bracelets.status === "ready" && paired !== null ? bracelets.data.length - paired : 0;
  const accounts = useApi(loadAccounts);
  const loaded = useApi(loadPlaces);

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
      <div className="mb-3 grid grid-cols-2 gap-3 lg:grid-cols-4">
        <StatTile label="Sign-ups" value={count(accounts)} hint="accounts in the app" />
        <StatTile
          label="Bracelets"
          value={paired === null ? "–" : paired.toLocaleString("en")}
          hint={unpaired ? `paired to an attendee, ${unpaired.toLocaleString("en")} more not paired yet` : "paired to an attendee"}
        />
        <StatTile label="Basestations" value={`${stations.filter((s) => s.online).length} of ${stations.length}`} hint="online" />
        <StatTile
          label="Updates"
          value={arrivals.filter((t) => now - t < 60_000).length.toLocaleString("en")}
          hint="in the last minute"
        />
      </div>
      <CrowdMap bracelets={bracelets} places={places}>
        <Basestations stations={stations} />
      </CrowdMap>
    </>
  );
}
