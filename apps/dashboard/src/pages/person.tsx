import { useCallback, useEffect, type ReactNode } from "react";
import { ChevronLeft, CreditCard, Footprints, TriangleAlert, UserX } from "lucide-react";
import { Link, useParams } from "react-router";
import { ChargeStatus, timestampDate, type Bracelet, type Charge, type EvdClient, type Visit } from "@evd/sdk";
import { BarList } from "@/components/charts";
import { EmptyState } from "@/components/empty-state";
import { HeatLegend, MapView, SceneSkeleton } from "@/components/map-view";
import { PageHeader } from "@/components/layout";
import { BarListSkeleton, StatsSkeleton, TableSkeleton } from "@/components/skeletons";
import { Stat, Stats } from "@/components/stats";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { Loading, Skeleton } from "@/components/ui/skeleton";
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { countryName, genderWord } from "@/lib/audience";
import { wearerName } from "@/lib/bracelets";
import { useLiveEvents } from "@/lib/events";
import { useFestivalMap } from "@/lib/festival-map";
import { useFestivals } from "@/lib/festivals";
import { formatCents, formatClock, formatDay, formatDuration } from "@/lib/format";
import { useLocatedBracelets, type LocatedBracelet } from "@/lib/locations";
import { chargeStatus } from "@/lib/payments";
import { loadPlaces, placeNamer } from "@/lib/places";
import { useApi, useReloadable, type Loadable } from "@/lib/use-api";
import { cn } from "@/lib/utils";

const loadGroups = (crowd: EvdClient) => crowd.groups.list({}).then((r) => r.groups);
const loadMerchants = (crowd: EvdClient) => crowd.payments.listMerchants({}).then((r) => r.merchants);

/** About eight rows, so both tables fit below the map. */
const TABLE_HEIGHT = "has-data-[slot=table]:max-h-[29rem]";

interface Stay {
  placeId: number;
  from: Date;
  to: Date;
  ms: number;
}

function toStay({ placeId, arrivedAt, leftAt }: Visit): Stay[] {
  if (!arrivedAt || !leftAt) return [];
  const [from, to] = [timestampDate(arrivedAt), timestampDate(leftAt)];
  return [{ placeId, from, to, ms: to.getTime() - from.getTime() }];
}

function formatWhen(date: Date): string {
  const today = date.toDateString() === new Date().toDateString();
  return today ? formatClock(date) : `${formatDay(date)}, ${formatClock(date)}`;
}

function about({ demographics, id, batteryPct }: Bracelet): string {
  return [
    demographics?.birthYear && `Born ${demographics.birthYear}`,
    genderWord(demographics?.gender),
    demographics?.country && countryName(demographics.country),
    `Bracelet ${id}`,
    batteryPct > 0 && `${batteryPct}% battery`,
  ]
    .filter(Boolean)
    .join(" · ");
}

function BackLink() {
  return (
    <Link
      to="/users"
      className="mb-3 -ml-1 inline-flex self-start items-center gap-1 rounded-sm text-sm text-muted-foreground outline-none hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring"
    >
      <ChevronLeft aria-hidden className="size-4" /> Users
    </Link>
  );
}

/** Either the data, or why there's nothing to show. */
function Section<T>({ title, description, loaded, what, skeleton, empty, className, children }: {
  title: string;
  description: string;
  loaded: Loadable<T[]>;
  what: string;
  /** While it loads. */
  skeleton: ReactNode;
  empty: ReactNode;
  className?: string;
  children: (rows: T[]) => ReactNode;
}) {
  return (
    <Card className={className}>
      <CardHeader>
        <CardTitle>{title}</CardTitle>
        <CardDescription>{description}</CardDescription>
      </CardHeader>
      {loaded.status === "error" ? (
        <EmptyState icon={TriangleAlert} title={`Couldn't load ${what}`} description="This page tries again every 30 seconds." />
      ) : loaded.status === "loading" ? (
        <Loading>{skeleton}</Loading>
      ) : loaded.data.length === 0 ? (
        empty
      ) : (
        children(loaded.data)
      )}
    </Card>
  );
}

function Crew({ id, wearers, placeName }: { id: string; wearers: LocatedBracelet[]; placeName: (id: number) => string }) {
  const groups = useApi(loadGroups);
  if (groups.status === "error") return null;
  if (groups.status === "loading") {
    return (
      <Card>
        <Loading>
          <CardHeader>
            <Skeleton className="h-3.5 w-28" />
            <Skeleton className="h-3 w-56" />
          </CardHeader>
          <CardContent className="mt-4 flex flex-col gap-4">
            <Skeleton className="h-3.5" />
            <Skeleton className="h-3.5" />
            <Skeleton className="h-3.5" />
          </CardContent>
        </Loading>
      </Card>
    );
  }
  const byId = new Map(wearers.map((w) => [w.bracelet.id, w]));
  return groups.data
    .filter((group) => group.members.includes(id))
    .map((group) => (
      <Card key={group.id}>
        <CardHeader>
          <CardTitle>{group.name}</CardTitle>
          <CardDescription>The group they're here with, and where everyone is.</CardDescription>
        </CardHeader>
        <CardContent>
          <ul className="divide-y text-sm">
            {group.members
              .filter((member) => member !== id)
              .map((member) => {
                const friend = byId.get(member);
                return (
                  <li key={member} className="flex items-center justify-between gap-3 py-2">
                    <Link
                      to={`/users/${member}`}
                      className="truncate rounded-sm outline-none hover:text-primary hover:underline focus-visible:ring-2 focus-visible:ring-ring"
                    >
                      {friend ? wearerName(friend.bracelet) : member}
                    </Link>
                    <span className="shrink-0 text-muted-foreground">
                      {friend?.placeId === undefined ? "Not heard lately" : placeName(friend.placeId)}
                    </span>
                  </li>
                );
              })}
          </ul>
        </CardContent>
      </Card>
    ));
}

/** Newest first. A payment shows up as soon as it is settled. */
function useCharges(id: string): Loadable<Charge[]> {
  const { state, reload } = useReloadable(useCallback((crowd: EvdClient) => crowd.payments.listCharges({ bracelet: id }).then((r) => r.charges), [id]));
  const { onCharge } = useLiveEvents();
  useEffect(() => onCharge(({ bracelet }) => void (bracelet === id && reload())), [onCharge, id, reload]);
  return state;
}

function Payments({ charges }: { charges: Loadable<Charge[]> }) {
  const merchants = useApi(loadMerchants);
  const names = new Map(merchants.status === "ready" ? merchants.data.map((m) => [m.id, m.name]) : []);
  return (
    <Section
      title="Payments"
      description="Newest first."
      loaded={charges}
      what="payments"
      skeleton={<TableSkeleton rows={4} columns={["When", "Merchant", "Status", "Amount"]} />}
      className={TABLE_HEIGHT}
      empty={<EmptyState icon={CreditCard} title="No payments yet" description="A payment appears here once they approve or decline one." />}
    >
      {(rows) => (
        <Table>
          <TableHeader>
            <TableRow>
              <TableHead>When</TableHead>
              <TableHead>Merchant</TableHead>
              <TableHead>Status</TableHead>
              <TableHead className="text-right">Amount</TableHead>
            </TableRow>
          </TableHeader>
          <TableBody>
            {rows.map((charge) => {
              const paid = charge.status === ChargeStatus.APPROVED;
              return (
                <TableRow key={charge.id}>
                  <TableCell className="text-muted-foreground tabular-nums">
                    {charge.createdAt ? formatWhen(timestampDate(charge.createdAt)) : "–"}
                  </TableCell>
                  <TableCell className="font-medium">{names.get(charge.merchantId) ?? `Merchant ${charge.merchantId}`}</TableCell>
                  <TableCell className={cn(!paid && "text-muted-foreground")}>
                    <span className="inline-block first-letter:uppercase">{chargeStatus(charge.status)}</span>
                  </TableCell>
                  <TableCell className={cn("text-right tabular-nums", !paid && "text-muted-foreground line-through")}>
                    {formatCents(charge.amountCents)}
                  </TableCell>
                </TableRow>
              );
            })}
          </TableBody>
        </Table>
      )}
    </Section>
  );
}

function Profile({ wearer, wearers }: { wearer: LocatedBracelet; wearers: LocatedBracelet[] }) {
  const { bracelet, placeId } = wearer;
  const { id } = bracelet;
  const { current } = useFestivals();
  const everyVisit = useApi(useCallback((crowd: EvdClient) => crowd.bracelets.visits({ id }).then((r) => r.visits.flatMap(toStay)), [id]));
  const charges = useCharges(id);
  const places = useApi(loadPlaces);
  const { state: map } = useFestivalMap();
  const { placeOnline } = useLiveEvents();

  const everywhere = places.status === "ready" ? places.data : [];
  const onMap = everywhere.filter((place) => place.festivalId === current.id);
  const elsewhere = new Set(everywhere.filter((place) => place.festivalId !== current.id).map((place) => place.id));
  const placeName = placeNamer(everywhere);
  const visits: typeof everyVisit =
    everyVisit.status === "ready"
      ? { status: "ready", data: everyVisit.data.filter((stay) => !elsewhere.has(stay.placeId)) }
      : everyVisit;
  const stays = visits.status === "ready" ? visits.data : [];
  const spent = new Map<number, number>();
  for (const stay of stays) spent.set(stay.placeId, (spent.get(stay.placeId) ?? 0) + stay.ms);
  const total = stays.reduce((sum, stay) => sum + stay.ms, 0);
  const [first, last] = [stays[0], stays.at(-1)];
  const paid = charges.status === "ready" ? charges.data.filter((c) => c.status === ChargeStatus.APPROVED) : [];

  const points = onMap.flatMap((p) => {
    const { id: place, online } = p;
    const ms = spent.get(place);
    if (ms === undefined) return [];
    const trips = stays.filter((stay) => stay.placeId === place).length;
    return [{
      ...p,
      heat: ms,
      value: formatDuration(ms),
      detail: trips === 1 ? "one visit" : `${trips} visits`,
      online: placeOnline.get(place) ?? online,
    }];
  });

  const nowHere = placeId !== undefined && last?.placeId === placeId;
  const hints = {
    now: placeId === undefined ? "not heard in the last two minutes" : nowHere ? `since ${formatWhen(last.from)}` : "right now",
    time: first ? `first seen ${formatWhen(first.from)}` : visits.status === "ready" ? "not seen yet" : "unknown",
    paid: paid.length === 0 ? "no payments" : paid.length === 1 ? "in one payment" : `in ${paid.length} payments`,
  };
  const noVisits = (
    <EmptyState icon={Footprints} title="Nowhere yet" description="Places show up here once a basestation hears their bracelet." />
  );

  return (
    <>
      <BackLink />
      <PageHeader title={wearerName(bracelet)} description={about(bracelet)} />
      <Stats>
        <Stat
          label="Now at"
          value={placeId === undefined ? "–" : places.status === "loading" ? undefined : placeName(placeId)}
          hint={hints.now}
        />
        <Stat
          label="Time at the festival"
          value={visits.status === "loading" ? undefined : first ? formatDuration(total) : "–"}
          hint={visits.status === "loading" ? undefined : hints.time}
        />
        <Stat
          label="Places visited"
          value={visits.status === "loading" || places.status === "loading" ? undefined : visits.status === "ready" ? String(points.length) : "–"}
          hint={places.status === "loading" ? undefined : `of ${onMap.length} on the map`}
        />
        <Stat
          label="Spent"
          value={charges.status === "loading" ? undefined : charges.status === "ready" ? formatCents(paid.reduce((sum, c) => sum + c.amountCents, 0)) : "–"}
          hint={charges.status === "loading" ? undefined : charges.status === "ready" ? hints.paid : "unknown"}
        />
      </Stats>
      <div className="grid items-start gap-3 xl:grid-cols-[1fr_26rem]">
        <Section
          title="Personal heatmap"
          description="Where they've spent their time."
          loaded={visits}
          what="where they've been"
          skeleton={<CardContent><SceneSkeleton /></CardContent>}
          empty={noVisits}
        >
          {() => (
            <CardContent>
              {map.status === "loading" ? (
                <Loading>
                  <SceneSkeleton />
                </Loading>
              ) : (
                <MapView map={map.status === "ready" ? map.data : null} pins={points} layer={{ show: "heat", heats: points.map(({ id, heat }) => [id, heat]) }}>
                  <HeatLegend less="Less time" more="More" />
                </MapView>
              )}
            </CardContent>
          )}
        </Section>
        <div className="flex flex-col gap-3">
          <Section
            title="Time at each place"
            description="All visits added up."
            loaded={visits}
            what="time at each place"
            skeleton={<CardContent><BarListSkeleton rows={5} /></CardContent>}
            empty={noVisits}
          >
            {() => (
              <CardContent>
                <BarList
                  bars={[...spent].map(([place, ms]) => ({ id: place, label: placeName(place), value: ms })).sort((a, b) => b.value - a.value)}
                  total={total}
                  format={formatDuration}
                />
              </CardContent>
            )}
          </Section>
          <Crew id={id} wearers={wearers} placeName={placeName} />
        </div>
      </div>
      <div className="mt-3 grid items-start gap-3 lg:grid-cols-2">
        <Payments charges={charges} />
        <Section
          title="Visits"
          description="Newest first."
          loaded={visits}
          what="visits"
          skeleton={<TableSkeleton rows={4} columns={["When", "Place", "Stayed"]} />}
          empty={noVisits}
          className={TABLE_HEIGHT}
        >
          {(rows) => (
            <Table>
              <TableHeader>
                <TableRow>
                  <TableHead>When</TableHead>
                  <TableHead>Place</TableHead>
                  <TableHead className="text-right">Stayed</TableHead>
                </TableRow>
              </TableHeader>
              <TableBody>
                {[...rows].reverse().map((stay, i) => (
                  <TableRow key={stay.from.getTime()}>
                    <TableCell className="text-muted-foreground tabular-nums">
                      {formatWhen(stay.from)}–{i === 0 && nowHere ? "now" : formatClock(stay.to)}
                    </TableCell>
                    <TableCell className="font-medium">{placeName(stay.placeId)}</TableCell>
                    <TableCell className="text-right tabular-nums">{formatDuration(stay.ms)}</TableCell>
                  </TableRow>
                ))}
              </TableBody>
            </Table>
          )}
        </Section>
      </div>
    </>
  );
}

function PersonSkeleton() {
  return (
    <>
      <BackLink />
      <Loading className="mb-6">
        <Skeleton className="h-8 w-56" />
        <Skeleton className="mt-3 h-4 w-96" />
      </Loading>
      <StatsSkeleton labels={["Now at", "Time at the festival", "Places visited", "Spent"]} />
      <div className="grid items-start gap-3 xl:grid-cols-[1fr_26rem]">
        <Skeleton className="h-[32rem] rounded-xl" />
        <Skeleton className="h-72 rounded-xl" />
      </div>
    </>
  );
}

export function Person() {
  const { id } = useParams();
  const wearers = useLocatedBracelets();

  if (wearers.status === "loading") return <PersonSkeleton />;
  const wearer = wearers.status === "ready" ? wearers.data.find((w) => w.bracelet.id === id) : undefined;
  if (wearers.status === "ready" && wearer) return <Profile key={id} wearer={wearer} wearers={wearers.data} />;
  return (
    <>
      <BackLink />
      <Card>
        {wearers.status === "error" ? (
          <EmptyState
            icon={TriangleAlert}
            title="Couldn't load this person"
            description="The API didn't answer. This page tries again every 30 seconds."
          />
        ) : (
          <EmptyState icon={UserX} title="Nobody wears this bracelet" description={`No one is paired to ${id}.`} />
        )}
      </Card>
    </>
  );
}
