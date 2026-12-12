import { useEffect, useState } from "react";
import { CircleCheck, CircleSlash } from "lucide-react";
import { CrowdMap } from "@/components/crowd-map";
import { Stat, Stats } from "@/components/stats";
import { UpdateBars } from "@/components/update-bars";
import { api } from "@/lib/api";
import { isPaired } from "@/lib/bracelets";
import { useLiveEvents } from "@/lib/events";
import { useFestivals } from "@/lib/festivals";
import { useLocatedBracelets } from "@/lib/locations";
import { loadPlaces, type Station } from "@/lib/places";
import { useApi, type Loadable } from "@/lib/use-api";
import { cn } from "@/lib/utils";

const loadAccounts = () => api.attendees.audience({}).then((r) => r.accounts);

function useNow(intervalMs: number) {
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    const id = setInterval(() => setNow(Date.now()), intervalMs);
    return () => clearInterval(id);
  }, [intervalMs]);
  return now;
}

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

function Basestations({ stations }: { stations: Station[] }) {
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
              <li key={id} className={cn("flex items-center gap-1.5", !online && "text-muted-foreground")}>
                {online ? <CircleCheck aria-hidden className="size-3.5 text-success" /> : <CircleSlash aria-hidden className="size-3.5" />}
                {name}
                <span className={cn(online && "sr-only")}>{online ? "online" : "offline"}</span>
              </li>
            ))}
        </ul>
      )}
    </section>
  );
}

export function Overview() {
  const { arrivals, placeOnline } = useLiveEvents();
  const { current } = useFestivals();
  const now = useNow(5_000);
  const bracelets = useLocatedBracelets();
  const unpaired = bracelets.status === "ready" ? bracelets.data.filter((b) => !isPaired(b.bracelet)).length : 0;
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
      <div className="mb-8 flex">
        <Stats className="mb-0 grid-cols-[repeat(3,auto)]">
          <Stat label="Sign-ups" value={figure(accounts, (n) => n.toLocaleString("en"))} hint="accounts in the app" />
          <Stat
            label="Bracelets"
            value={figure(bracelets, (all) => (all.length - unpaired).toLocaleString("en"))}
            hint={unpaired ? `paired, ${unpaired.toLocaleString("en")} more not yet` : "paired to an attendee"}
          />
          <Stat label="Basestations" value={figure(places, () => `${stations.filter((s) => s.online).length}/${stations.length}`)} hint="online" />
        </Stats>
        <div className="flex min-w-0 flex-1 items-end gap-6 border-l pl-6">
          <UpdateBars className="min-w-0 flex-1 self-stretch text-highlight" />
          <Stats className="mb-0 grid-cols-1 border-l pl-6">
            <Stat
              label="Updates"
              value={arrivals.filter((t) => now - t < 60_000).length.toLocaleString("en")}
              hint="in the last minute"
            />
          </Stats>
        </div>
      </div>
      <CrowdMap bracelets={bracelets} places={places}>
        <Basestations stations={stations} />
      </CrowdMap>
    </>
  );
}
