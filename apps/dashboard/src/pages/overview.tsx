import { useEffect, useState } from "react";
import { Link } from "react-router";
import { CircleCheck, CircleSlash, Radio, RadioTower } from "lucide-react";
import { timestampDate, type Event } from "@evd/sdk";
import { EmptyState } from "@/components/empty-state";
import { PageHeader } from "@/components/layout";
import { StatTile } from "@/components/stat-tile";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { api } from "@/lib/api";
import { useLiveEvents } from "@/lib/events";
import { formatCents } from "@/lib/format";
import { chargeStatus } from "@/lib/payments";
import { loadPlaces } from "@/lib/places";
import { useApi, type Loadable } from "@/lib/use-api";

const loadBracelets = () => api.bracelets.list({}).then((r) => r.bracelets);
const loadAccounts = () => api.attendees.audience({}).then((r) => r.accounts);

function useNow(intervalMs: number) {
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    const id = setInterval(() => setNow(Date.now()), intervalMs);
    return () => clearInterval(id);
  }, [intervalMs]);
  return now;
}

interface FeedLine {
  kind: string;
  bracelet?: string;
  /** Follows the name of whoever wears the bracelet, if there is one. */
  text: string;
}

function describe(event: Event, place: (id: number) => string): FeedLine {
  const { kind } = event;
  switch (kind.case) {
    case "moved":
      return { kind: "Moved", bracelet: kind.value.bracelet, text: `to ${place(kind.value.toPlace)}` };
    case "delivered":
      return { kind: "Delivered", bracelet: kind.value.bracelet, text: `got message ${kind.value.messageId}` };
    case "input":
      return { kind: "Button", bracelet: kind.value.bracelet, text: `at ${place(kind.value.placeId)}` };
    case "charge":
      return { kind: "Charge", bracelet: kind.value.bracelet, text: `${formatCents(kind.value.amountCents)}, ${chargeStatus(kind.value.status)}` };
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
  const wearers = new Map(bracelets.status === "ready" ? bracelets.data.map((b) => [b.id, b.displayName]) : []);
  const placeName = (id: number) => stations.get(id)?.name ?? `Place ${id}`;
  const onlineCount = [...stations.values()].filter((s) => s.online).length;

  return (
    <>
      <PageHeader title="Overview" description="What's happening on the festival grounds right now." />
      <div className="grid grid-cols-2 gap-3 lg:grid-cols-4">
        <StatTile label="Sign-ups" value={count(accounts)} hint="accounts in the app" />
        <StatTile label="Bracelets" value={bracelets.status === "ready" ? bracelets.data.length.toLocaleString("en") : "–"} hint="paired to an attendee" />
        <StatTile label="Basestations" value={`${onlineCount} of ${stations.size}`} hint="online" />
        <StatTile
          label="Events"
          value={arrivals.filter((t) => now - t < 60_000).length.toLocaleString("en")}
          hint="in the last minute"
        />
      </div>
      <div className="mt-3 grid min-h-0 items-start gap-3 lg:grid-cols-[1fr_18rem] lg:grid-rows-[minmax(0,1fr)]">
        <Card className="has-data-[slot=table]:max-h-full">
          <CardHeader>
            <CardTitle>Live feed</CardTitle>
            <CardDescription>Newest first.</CardDescription>
          </CardHeader>
          {feed.length === 0 ? (
            <EmptyState icon={Radio} title="Nothing yet" description="Events show up here as basestations hear bracelets." />
          ) : (
            <Table>
              <TableHeader>
                <TableRow>
                  <TableHead className="w-28">Time</TableHead>
                  <TableHead className="w-32">Event</TableHead>
                  <TableHead>What happened</TableHead>
                </TableRow>
              </TableHeader>
              <TableBody>
                {feed.map(({ seq, event }) => {
                  const { kind, bracelet, text } = describe(event, placeName);
                  return (
                    <TableRow key={seq}>
                      <TableCell className="py-2 text-muted-foreground tabular-nums">
                        {event.at ? timestampDate(event.at).toLocaleTimeString("en-GB") : "–"}
                      </TableCell>
                      <TableCell className="py-2 font-medium">{kind}</TableCell>
                      <TableCell className="py-2 whitespace-normal">
                        {bracelet && (
                          <>
                            <Link
                              to={`/bracelets/${bracelet}`}
                              className="rounded-sm outline-none hover:text-primary hover:underline focus-visible:ring-2 focus-visible:ring-ring"
                            >
                              {wearers.get(bracelet) ?? bracelet}
                            </Link>{" "}
                          </>
                        )}
                        {text}
                      </TableCell>
                    </TableRow>
                  );
                })}
              </TableBody>
            </Table>
          )}
        </Card>
        <Card className="max-h-full">
          <CardHeader>
            <CardTitle>Basestations</CardTitle>
          </CardHeader>
          {stations.size === 0 ? (
            <EmptyState icon={RadioTower} title="No basestations" description="Each one appears here once it connects." />
          ) : (
            <CardContent tabIndex={0} className="min-h-0 overflow-y-auto outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-inset">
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
