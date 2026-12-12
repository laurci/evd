import { useEffect, useState } from "react";
import { timestampDate, type Event } from "@evd/sdk";
import { PageHeader } from "@/components/layout";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { api } from "@/lib/api";
import { useLiveEvents } from "@/lib/events";

function useNow(intervalMs: number) {
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    const id = setInterval(() => setNow(Date.now()), intervalMs);
    return () => clearInterval(id);
  }, [intervalMs]);
  return now;
}

function describe(event: Event): { kind: string; text: string } {
  const { kind } = event;
  switch (kind.case) {
    case "moved":
      return { kind: "moved", text: `${kind.value.bracelet} → place ${kind.value.toPlace}` };
    case "delivered":
      return { kind: "delivered", text: `msg #${kind.value.messageId} to ${kind.value.bracelet}` };
    case "input":
      return { kind: "input", text: `${kind.value.bracelet} pressed at place ${kind.value.placeId}` };
    case "charge":
      return { kind: "charge", text: `charge #${kind.value.id} · ${(kind.value.amountCents / 100).toFixed(2)}` };
    case "occupancy":
      return { kind: "occupancy", text: `${kind.value.places.reduce((n, p) => n + p.bracelets, 0)} bracelets placed` };
    case "placeStatus":
      return { kind: "place", text: `place ${kind.value.placeId} ${kind.value.online ? "online" : "offline"}` };
    case undefined:
      return { kind: "unknown", text: "" };
  }
}

function Kpi({ label, value, hint }: { label: string; value: string; hint: string }) {
  return (
    <Card>
      <CardHeader>
        <CardDescription className="font-mono uppercase tracking-widest">{label}</CardDescription>
        <CardTitle className="text-4xl font-black tabular-nums">{value}</CardTitle>
      </CardHeader>
      <CardContent className="text-xs text-muted-foreground">{hint}</CardContent>
    </Card>
  );
}

export function Overview() {
  const { feed, arrivals } = useLiveEvents();
  const now = useNow(5_000);
  const [bracelets, setBracelets] = useState<number>();
  const [online, setOnline] = useState<Map<number, boolean>>(new Map());

  useEffect(() => {
    api.bracelets.list({}).then((r) => setBracelets(r.bracelets.length), () => setBracelets(undefined));
    api.places.list({}).then(
      (r) => setOnline(new Map(r.places.map((p) => [p.id, p.online]))),
      () => undefined,
    );
  }, []);

  const latest = feed[0];
  useEffect(() => {
    if (latest?.kind.case !== "placeStatus") return;
    const { placeId, online: up } = latest.kind.value;
    setOnline((prev) => new Map(prev).set(placeId, up));
  }, [latest]);

  const perMinute = arrivals.filter((t) => now - t < 60_000).length;
  const onlineCount = [...online.values()].filter(Boolean).length;

  return (
    <>
      <PageHeader title="Overview" description="Live pulse of the festival grounds." />
      <div className="grid grid-cols-1 gap-4 md:grid-cols-3">
        <Kpi label="Bracelets" value={bracelets?.toString() ?? "–"} hint="paired with the attendee app" />
        <Kpi label="Basestations" value={`${onlineCount}/${online.size}`} hint="online / installed" />
        <Kpi label="Events / min" value={perMinute.toString()} hint="over the last 60 seconds" />
      </div>
      <Card className="mt-6">
        <CardHeader>
          <CardTitle>Live feed</CardTitle>
          <CardDescription>Most recent first, streamed over the WebSocket.</CardDescription>
        </CardHeader>
        <CardContent>
          {feed.length === 0 ? (
            <p className="py-8 text-center text-sm text-muted-foreground">Waiting for events…</p>
          ) : (
            <ol className="divide-y font-mono text-xs">
              {feed.slice(0, 50).map((event, i) => {
                const { kind, text } = describe(event);
                return (
                  <li key={feed.length - i} className="grid grid-cols-[6rem_7rem_1fr] gap-3 py-2">
                    <span className="text-muted-foreground">
                      {event.at ? timestampDate(event.at).toLocaleTimeString() : "—"}
                    </span>
                    <span className="text-primary">{kind}</span>
                    <span className="truncate">{text}</span>
                  </li>
                );
              })}
            </ol>
          )}
        </CardContent>
      </Card>
    </>
  );
}
