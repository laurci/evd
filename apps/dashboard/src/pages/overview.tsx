import { useEffect, useState } from "react";
import { CircleCheck, CircleSlash, Radio, RadioTower } from "lucide-react";
import { timestampDate, type Event } from "@evd/sdk";
import { EmptyState } from "@/components/empty-state";
import { PageHeader } from "@/components/layout";
import { StatTile } from "@/components/stat-tile";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { api } from "@/lib/api";
import { useLiveEvents } from "@/lib/events";
import { useApi, type Loadable } from "@/lib/use-api";

const loadBracelets = () => api.bracelets.list({}).then((r) => r.bracelets.length);
const loadAccounts = () => api.attendees.audience({}).then((r) => r.accounts);
const loadPlaces = () => api.places.list({}).then((r) => r.places);

function useNow(intervalMs: number) {
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    const id = setInterval(() => setNow(Date.now()), intervalMs);
    return () => clearInterval(id);
  }, [intervalMs]);
  return now;
}

function describe(event: Event, place: (id: number) => string): { kind: string; text: string } {
  const { kind } = event;
  switch (kind.case) {
    case "moved":
      return { kind: "Moved", text: `${kind.value.bracelet} to ${place(kind.value.toPlace)}` };
    case "delivered":
      return { kind: "Delivered", text: `Message ${kind.value.messageId} to ${kind.value.bracelet}` };
    case "input":
      return { kind: "Button", text: `${kind.value.bracelet} at ${place(kind.value.placeId)}` };
    case "charge":
      return { kind: "Charge", text: `Charge ${kind.value.id}, ${(kind.value.amountCents / 100).toFixed(2)}` };
    case "occupancy":
      return { kind: "Occupancy", text: `${kind.value.places.reduce((n, p) => n + p.bracelets, 0)} bracelets placed` };
    case "placeStatus":
      return { kind: "Station", text: `${place(kind.value.placeId)} ${kind.value.online ? "came online" : "went offline"}` };
    case undefined:
      return { kind: "Unknown", text: "" };
  }
}

function count(loadable: Loadable<number>): string {
  return loadable.status === "ready" ? loadable.data.toLocaleString("en") : "–";
}

export function Overview() {
  const { feed, arrivals, placeOnline } = useLiveEvents();
  const now = useNow(5_000);
  const bracelets = useApi(loadBracelets);
  const accounts = useApi(loadAccounts);
  const places = useApi(loadPlaces);

  const installed = places.status === "ready" ? places.data : [];
  const stations = new Map(installed.map((p) => [p.id, { name: p.name, online: p.online }]));
  for (const [id, online] of placeOnline) {
    stations.set(id, { name: stations.get(id)?.name ?? `Place ${id}`, online });
  }
  const placeName = (id: number) => stations.get(id)?.name ?? `Place ${id}`;
  const onlineCount = [...stations.values()].filter((s) => s.online).length;

  return (
    <>
      <PageHeader title="Overview" description="What's happening on the festival grounds right now." />
      <div className="grid grid-cols-2 gap-3 lg:grid-cols-4">
        <StatTile label="Sign-ups" value={count(accounts)} hint="accounts in the app" />
        <StatTile label="Bracelets" value={count(bracelets)} hint="paired to an attendee" />
        <StatTile label="Basestations" value={`${onlineCount} of ${stations.size}`} hint="online" />
        <StatTile
          label="Events"
          value={arrivals.filter((t) => now - t < 60_000).length.toLocaleString("en")}
          hint="in the last minute"
        />
      </div>
      <div className="mt-3 grid items-start gap-3 lg:grid-cols-[1fr_18rem]">
        <Card>
          <CardHeader>
            <CardTitle>Live feed</CardTitle>
            <CardDescription>Newest first.</CardDescription>
          </CardHeader>
          {feed.length === 0 ? (
            <EmptyState icon={Radio} title="Nothing yet" description="Events show up here as basestations hear bracelets." />
          ) : (
            <CardContent>
              <ol className="divide-y text-sm">
                {feed.slice(0, 50).map((event, i) => {
                  const { kind, text } = describe(event, placeName);
                  return (
                    <li key={feed.length - i} className="grid grid-cols-[4.5rem_1fr] gap-x-3 py-2 sm:grid-cols-[4.5rem_5.5rem_1fr]">
                      <span className="text-muted-foreground tabular-nums">
                        {event.at ? timestampDate(event.at).toLocaleTimeString("en-GB") : "–"}
                      </span>
                      <span className="font-medium">{kind}</span>
                      <span className="col-start-2 sm:col-start-auto">
                        {text}
                      </span>
                    </li>
                  );
                })}
              </ol>
            </CardContent>
          )}
        </Card>
        <Card>
          <CardHeader>
            <CardTitle>Basestations</CardTitle>
          </CardHeader>
          {stations.size === 0 ? (
            <EmptyState icon={RadioTower} title="No basestations" description="Each one appears here once it connects." />
          ) : (
            <CardContent>
              <ul className="divide-y text-sm">
                {[...stations].map(([id, { name, online }]) => (
                  <li key={id} className="flex items-center justify-between gap-3 py-2">
                    <span className="truncate">{name}</span>
                    <span className="flex items-center gap-1.5 text-muted-foreground">
                      {online ? (
                        <CircleCheck aria-hidden className="size-4 text-success" />
                      ) : (
                        <CircleSlash aria-hidden className="size-4" />
                      )}
                      {online ? "Online" : "Offline"}
                    </span>
                  </li>
                ))}
              </ul>
            </CardContent>
          )}
        </Card>
      </div>
    </>
  );
}
