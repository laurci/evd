import { useCallback, useEffect, useMemo, type ReactNode } from "react";
import { CreditCard, Footprints, TriangleAlert, UserX, Watch } from "lucide-react";
import { Link, useParams } from "react-router";
import { ChargeStatus, Subject, timestampDate, type Charge, type Demographics, type Person as Attendee } from "@evd/sdk";
import { Avatar, UnpairedAvatar } from "@/components/avatar";
import { BarList, VersusLegend } from "@/components/charts";
import { EmptyState } from "@/components/empty-state";
import { basketText } from "@/components/journey-card";
import { HeatLegend, MapView, SceneSkeleton } from "@/components/map-view";
import { BackLink, PageHeader } from "@/components/layout";
import { Comparison, JourneyAndTaste, PersonInsightsSkeleton, standingOf } from "@/components/person-insights";
import { BarListSkeleton, StatsSkeleton, TableSkeleton } from "@/components/skeletons";
import { Stat, Stats } from "@/components/stats";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { Loading, Skeleton } from "@/components/ui/skeleton";
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import type { Crowd } from "@/lib/api";
import { countryName, genderWord, NOT_GIVEN, toSegment } from "@/lib/audience";
import { useLiveEvents } from "@/lib/events";
import { useFestivalMap } from "@/lib/festival-map";
import { formatCents, formatClock, formatDay, formatDuration } from "@/lib/format";
import { toStay, type Stay } from "@/lib/history";
import { average, loadInsights, timeShareAt, type Audience } from "@/lib/insights";
import { insightsUrl } from "@/lib/insights-view";
import { chargeStatus } from "@/lib/payments";
import { useEveryone, type LocatedPerson, type UnpairedBracelet } from "@/lib/people";
import { loadPlaces, placeNamer } from "@/lib/places";
import { useApi, useReloadable, type Loadable } from "@/lib/use-api";
import { cn } from "@/lib/utils";

const loadGroups = ({ api, festivalId }: Crowd) => api.groups.list({ festivalId }).then((r) => r.groups);
const loadMerchants = ({ api, festivalId }: Crowd) => api.payments.listMerchants({ festivalId }).then((r) => r.merchants);

/** About eight rows, so both tables fit below the map. */
const TABLE_HEIGHT = "has-data-[slot=table]:max-h-[29rem]";

function formatWhen(date: Date): string {
  const today = date.toDateString() === new Date().toDateString();
  return today ? formatClock(date) : `${formatDay(date)}, ${formatClock(date)}`;
}

function about({ profile, bracelets }: Attendee): string {
  const birthYear = profile?.demographics?.birthYear;
  const worn = bracelets.map(({ id, batteryPct }) => `Bracelet ${id}${batteryPct > 0 ? ` · ${batteryPct}% battery` : ""}`);
  return [...(birthYear ? [`Born ${birthYear}`] : []), ...(worn.length > 0 ? worn : ["No bracelet"])].join(" · ");
}

/** What they share with other people. Each one opens what those people are like. */
function Shared({ demographics }: { demographics: Demographics | undefined }) {
  const { ageBand, gender, country } = toSegment(demographics, 1, new Date().getFullYear());
  const links: [string | undefined, Partial<Audience>][] = [
    [ageBand === NOT_GIVEN ? undefined : ageBand, { age: [ageBand] }],
    [genderWord(demographics?.gender), { gender: [gender] }],
    [demographics?.country && countryName(demographics.country), { country: [country] }],
  ];
  return (
    <div className="flex gap-2">
      {links.map(
        ([label, audience]) =>
          label && (
            <Button key={label} asChild size="sm" variant="outline" title="See what people like this have in common">
              <Link to={insightsUrl(audience)}>{label}</Link>
            </Button>
          ),
      )}
    </div>
  );
}

const backLink = <BackLink to="/users">Users</BackLink>;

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

function Crew({ person, people, placeName }: { person: Attendee; people: LocatedPerson[]; placeName: (id: number) => string }) {
  const groups = useApi(loadGroups, Subject.GROUPS);
  if (groups.status === "error") return null;
  if (groups.status === "loading") {
    return (
      <Card className="mt-3">
        <Loading>
          <CardHeader>
            <Skeleton className="h-3.5 w-28" />
            <Skeleton className="h-3 w-56" />
          </CardHeader>
          <CardContent className="mt-4 grid grid-cols-4 gap-8">
            <Skeleton className="h-3.5" />
            <Skeleton className="h-3.5" />
            <Skeleton className="h-3.5" />
          </CardContent>
        </Loading>
      </Card>
    );
  }
  return groups.data
    .filter((group) => person.groupIds.includes(group.id))
    .map((group) => (
      <Card key={group.id} className="mt-3">
        <CardHeader>
          <CardTitle>
            <Link to={`/groups/${group.id}`} className="rounded-sm outline-none hover:text-primary hover:underline focus-visible:ring-2 focus-visible:ring-ring">
              {group.name}
            </Link>
          </CardTitle>
          <CardDescription>The group they're here with, and where everyone is.</CardDescription>
        </CardHeader>
        <CardContent>
          <ul className="grid grid-cols-4 gap-x-8 text-sm">
            {people
              .filter(({ person: friend }) => friend.id !== person.id && friend.groupIds.includes(group.id))
              .map(({ person: friend, name, placeId }) => (
                <li key={friend.id} className="flex items-center justify-between gap-3 border-b py-2">
                  <span className="flex min-w-0 items-center gap-2.5">
                    <Avatar name={name} photoId={friend.photoId} />
                    <Link
                      to={`/users/${friend.id}`}
                      className="truncate rounded-sm outline-none hover:text-primary hover:underline focus-visible:ring-2 focus-visible:ring-ring"
                    >
                      {name}
                    </Link>
                  </span>
                  <span className="shrink-0 text-muted-foreground">
                    {friend.bracelets.length === 0 ? "No bracelet" : placeId === undefined ? "Not heard lately" : placeName(placeId)}
                  </span>
                </li>
              ))}
          </ul>
        </CardContent>
      </Card>
    ));
}

/** Someone, or a bracelet that nobody wears. */
type Shown = LocatedPerson | UnpairedBracelet;

const isPerson = (shown: Shown): shown is LocatedPerson => "person" in shown;

/** Newest first. A payment shows up as soon as it is settled. */
function useCharges(shown: Shown, bracelets: string[]): Loadable<Charge[]> {
  const [attendeeId, bracelet] = isPerson(shown) ? [shown.person.id] : [undefined, shown.id];
  const { state, reload } = useReloadable(
    useCallback(
      ({ api, festivalId }: Crowd) => api.payments.listCharges({ attendeeId, bracelet, festivalId }).then((r) => r.charges),
      [attendeeId, bracelet],
    ),
  );
  const { onCharge } = useLiveEvents();
  useEffect(() => onCharge(({ bracelet }) => void (bracelet && bracelets.includes(bracelet) && reload())), [onCharge, bracelets, reload]);
  return state;
}

/** Everywhere any of the bracelets has been, oldest first. */
function useStays(bracelets: string[]): Loadable<Stay[]> {
  return useApi(
    useCallback(
      async ({ api, festivalId }: Crowd) => {
        const replies = await Promise.all(bracelets.map((id) => api.bracelets.visits({ id, festivalId })));
        return replies.flatMap(({ visits }) => visits.flatMap(toStay)).sort((a, b) => a.from.getTime() - b.from.getTime());
      },
      [bracelets],
    ),
  );
}

function Payments({ charges }: { charges: Loadable<Charge[]> }) {
  const merchants = useApi(loadMerchants, Subject.MERCHANTS);
  const names = new Map(merchants.status === "ready" ? merchants.data.map((m) => [m.id, m.name]) : []);
  return (
    <Section
      title="Payments"
      description="Newest first."
      loaded={charges}
      what="payments"
      skeleton={<TableSkeleton rows={4} columns={["When", "Merchant", "Items", "Status", "Amount"]} />}
      className={TABLE_HEIGHT}
      empty={<EmptyState icon={CreditCard} title="No payments yet" description="A payment appears here once they approve or decline one." />}
    >
      {(rows) => (
        <Table>
          <TableHeader>
            <TableRow>
              <TableHead>When</TableHead>
              <TableHead>Merchant</TableHead>
              <TableHead>Items</TableHead>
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
                  <TableCell className="min-w-40 whitespace-normal text-muted-foreground">{basketText(charge.lines) ?? "–"}</TableCell>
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

function Profile({ shown, people }: { shown: Shown; people: LocatedPerson[] }) {
  const { placeId } = shown;
  const person = isPerson(shown) ? shown.person : undefined;
  const name = isPerson(shown) ? shown.name : "Not paired yet";
  const worn = isPerson(shown) ? shown.person.bracelets.map(({ id }) => id).join() : shown.id;
  const bracelets = useMemo(() => (worn === "" ? [] : worn.split(",")), [worn]);
  const visits = useStays(bracelets);
  const charges = useCharges(shown, bracelets);
  const insights = useApi(loadInsights);
  const guest = person && String(person.id);
  const standing = useMemo(
    () => (insights.status === "ready" && guest !== undefined ? standingOf(insights.data, guest) : undefined),
    [insights, guest],
  );
  const peers = standing?.peers;
  const places = useApi(loadPlaces, Subject.PLACES);
  const { state: map } = useFestivalMap();
  const { placeOnline } = useLiveEvents();

  const onMap = places.status === "ready" ? places.data : [];
  const placeName = placeNamer(onMap);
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
  const hasBracelet = bracelets.length > 0;
  const hints = {
    now: !hasBracelet ? "no bracelet" : placeId === undefined ? "not heard in the last two minutes" : nowHere ? `since ${formatWhen(last.from)}` : "right now",
    time: first ? `first seen ${formatWhen(first.from)}` : visits.status === "ready" ? (hasBracelet ? "not seen yet" : "no bracelet") : "unknown",
    paid: paid.length === 0 ? "no payments" : paid.length === 1 ? "in one payment" : `in ${paid.length} payments`,
  };
  const noVisits = hasBracelet ? (
    <EmptyState icon={Footprints} title="Nowhere yet" description="Places show up here once a basestation hears their bracelet." />
  ) : (
    <EmptyState icon={Watch} title="No bracelet" description="Places show up here once they pair a bracelet in the app." />
  );

  return (
    <>
      {backLink}
      <PageHeader
        title={name}
        description={person ? about(person) : `Bracelet ${worn}`}
        picture={person ? <Avatar name={name} photoId={person.photoId} className="size-20" /> : <UnpairedAvatar className="size-20" />}
      >
        {person && <Shared demographics={person.profile?.demographics} />}
      </PageHeader>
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
          value={visits.status === "loading" || places.status === "loading" ? undefined : visits.status === "ready" && hasBracelet ? String(points.length) : "–"}
          hint={!hasBracelet ? "no bracelet" : places.status === "loading" ? undefined : `of ${onMap.length} on the map`}
        />
        <Stat
          label="Spent"
          value={charges.status === "loading" ? undefined : charges.status === "ready" ? formatCents(paid.reduce((sum, c) => sum + c.amountCents, 0)) : "–"}
          hint={charges.status === "loading" ? undefined : charges.status === "ready" ? hints.paid : "unknown"}
        />
      </Stats>
      {insights.status === "loading" && <PersonInsightsSkeleton />}
      {insights.status === "ready" && standing && (
        <>
          <Comparison standing={standing} />
          <JourneyAndTaste standing={standing} insights={insights.data} placeName={placeName} />
        </>
      )}
      <div className="grid gap-3 xl:grid-cols-[minmax(0,1fr)_26rem]">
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
                bars={[...spent]
                  .map(([place, ms]) => ({
                    id: place,
                    label: placeName(place),
                    value: ms,
                    other: peers && average(peers.people, (peer) => timeShareAt(peer, place)) * total,
                  }))
                  .sort((a, b) => b.value - a.value)}
                total={total}
                versus={`if they split their time like ${peers?.label}`}
                format={formatDuration}
              />
              {peers && (
                <div className="mt-4">
                  <VersusLegend who={name} versus={`The same time, split like ${peers.label}`} />
                </div>
              )}
            </CardContent>
          )}
        </Section>
      </div>
      {person && <Crew person={person} people={people} placeName={placeName} />}
      <div className="mt-3 grid items-start gap-3 lg:grid-cols-[minmax(0,3fr)_minmax(0,2fr)]">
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
      {backLink}
      <Loading className="mb-8 flex items-center gap-5">
        <Skeleton className="size-20 rounded-full" />
        <div>
          <Skeleton className="h-8 w-56" />
          <Skeleton className="mt-3 h-4 w-96" />
        </div>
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
  const { id = "" } = useParams();
  const { state: everyone } = useEveryone();

  if (everyone.status === "loading") return <PersonSkeleton />;
  if (everyone.status === "ready") {
    const { people, unpaired } = everyone.data;
    const person = people.find(({ person }) => String(person.id) === id || person.bracelets.some((worn) => worn.id === id));
    const shown = person ?? unpaired.find((bracelet) => bracelet.id === id);
    if (shown) return <Profile key={person?.person.id ?? id} shown={shown} people={people} />;
  }
  return (
    <>
      {backLink}
      <Card>
        {everyone.status === "error" ? (
          <EmptyState
            icon={TriangleAlert}
            title="Couldn't load this person"
            description="The API didn't answer. This page tries again every 30 seconds."
          />
        ) : (
          <EmptyState icon={UserX} title="Nobody here" description="This person isn't at this event, or nobody wears this bracelet and no basestation hears it." />
        )}
      </Card>
    </>
  );
}
