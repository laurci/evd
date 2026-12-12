import { useMemo, type ReactNode } from "react";
import { ChevronLeft, Footprints, TriangleAlert, UsersRound } from "lucide-react";
import { Link, useParams } from "react-router";
import type { Group as Friends } from "@evd/sdk";
import { BarList, VersusLegend } from "@/components/charts";
import { EmptyState } from "@/components/empty-state";
import { ChartCard, GridLegend, HeatGrid } from "@/components/insight-charts";
import { basketText, formatSpan, JourneyCard, toMarks, type JourneySpan } from "@/components/journey-card";
import { PageHeader } from "@/components/layout";
import { StatsSkeleton } from "@/components/skeletons";
import { Stat, Stats } from "@/components/stats";
import { Card, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { Loading, Skeleton } from "@/components/ui/skeleton";
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { NOT_GIVEN } from "@/lib/audience";
import { formatCents, formatClock, formatCount, formatDuration, formatPercent } from "@/lib/format";
import { activitiesIn, average, guestType, loadInsights, mean, ranked, sum, tally, timeShareAt, togetherness, type Activity, type Guest, type Insights } from "@/lib/insights";
import { placeNamer } from "@/lib/places";
import { useApi } from "@/lib/use-api";
import { cn } from "@/lib/utils";

function BackLink() {
  return (
    <Link
      to="/groups"
      className="mb-3 -ml-1 inline-flex items-center gap-1 self-start rounded-sm text-sm text-muted-foreground outline-none hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring"
    >
      <ChevronLeft aria-hidden className="size-4" /> Groups
    </Link>
  );
}

const listed = new Intl.ListFormat("en", { style: "long", type: "conjunction" });

/** "5 people, aged 21 to 34, from Romania and Moldova". */
function about(members: Guest[]): string {
  const ages = members.flatMap(({ segment }) => (segment.age === undefined ? [] : [segment.age])).sort((a, b) => a - b);
  const [youngest, oldest] = [ages[0], ages.at(-1)];
  const countries = ranked(tally(members.filter(({ segment }) => segment.country !== NOT_GIVEN).map(({ segment }) => [segment.country, 1])));
  return [
    members.length === 1 ? "1 person" : `${members.length} people`,
    youngest !== undefined && (youngest === oldest ? `aged ${youngest}` : `aged ${youngest} to ${oldest}`),
    countries.length > 0 && `from ${listed.format(countries.map(([country]) => country))}`,
  ]
    .filter(Boolean)
    .join(", ");
}

/** Stretches of time in which the same members were at a place. */
function gatherings(members: Activity[], placeName: (id: number) => string): JourneySpan[] {
  const places = new Set(members.flatMap(({ msAt }) => [...msAt.keys()]));
  return [...places].flatMap((placeId) => {
    const stays = members.flatMap(({ name, stays }) => stays.filter((stay) => stay.placeId === placeId).map((stay) => ({ name, ...stay })));
    const times = [...new Set(stays.flatMap(({ from, to }) => [from.getTime(), to.getTime()]))].sort((a, b) => a - b);
    return times.slice(1).flatMap((until, i) => {
      const [from, to] = [new Date(times[i]!), new Date(until)];
      const there = stays.filter((stay) => stay.from <= from && stay.to >= to).map(({ name }) => name);
      if (there.length === 0) return [];
      const tip = (
        <>
          <div>
            <span className="font-semibold">{there.length === members.length ? "Everyone" : `${there.length} of ${members.length}`}</span>{" "}
            <span className="text-muted-foreground">
              at {placeName(placeId)}, {formatSpan(from, to)}
            </span>
          </div>
          {there.length < members.length && <div>{listed.format(there)}</div>}
        </>
      );
      return [{ placeId, from, to, strength: there.length / members.length, tip }];
    });
  });
}

const favorite = <K,>(totals: ReadonlyMap<K, number>): K | undefined => ranked(totals)[0]?.[0];

function StrengthLegend({ people }: { people: number }) {
  const steps = Math.min(people, 5);
  return (
    <span className="flex items-center gap-2">
      One of them
      <span aria-hidden className="flex gap-0.5">
        {Array.from({ length: steps }, (_, i) => (
          <span key={i} className="h-2.5 w-5 rounded-[2px] bg-primary" style={{ opacity: 0.2 + ((i + 1) / steps) * 0.8 }} />
        ))}
      </span>
      Everyone
    </span>
  );
}

const unknown = <span className="text-muted-foreground">–</span>;

function Members({ members, there, company, placeName }: {
  members: Guest[];
  there: Activity[];
  /** Which part of their time someone spends with the others. Undefined while nobody else was heard. */
  company: ((id: string) => number) | undefined;
  placeName: (id: number) => string;
}) {
  return (
    <Card className="shrink-0">
      <CardHeader>
        <CardTitle>Members</CardTitle>
        <CardDescription>What each of them does. Pick someone to see their whole festival.</CardDescription>
      </CardHeader>
      <Table>
        <TableHeader>
          <TableRow>
            <TableHead>Name</TableHead>
            <TableHead>Type</TableHead>
            <TableHead>Favorite place</TableHead>
            <TableHead>Favorite item</TableHead>
            <TableHead className="text-right">Time there</TableHead>
            <TableHead className="text-right">With the group</TableHead>
            <TableHead className="text-right">Spent</TableHead>
          </TableRow>
        </TableHeader>
        <TableBody>
          {members.map(({ id, name }) => {
            const activity = there.find((activity) => activity.id === id);
            const place = activity && favorite(activity.msAt);
            return (
              <TableRow key={id} className="relative hover:bg-accent/50">
                <TableCell className="font-medium">
                  <Link
                    to={`/users/${id}`}
                    className="outline-none after:absolute after:inset-0 focus-visible:after:ring-2 focus-visible:after:ring-ring focus-visible:after:ring-inset"
                  >
                    {name}
                  </Link>
                </TableCell>
                {activity ? (
                  <>
                    <TableCell>{activity.ms > 0 ? guestType(activity.type) : unknown}</TableCell>
                    <TableCell>{place === undefined ? unknown : placeName(place)}</TableCell>
                    <TableCell>{favorite(activity.units) ?? unknown}</TableCell>
                    <TableCell className="text-right tabular-nums">{activity.ms > 0 ? formatDuration(activity.ms) : unknown}</TableCell>
                    <TableCell className="text-right tabular-nums">{activity.ms > 0 && company ? formatPercent(company(id)) : unknown}</TableCell>
                    <TableCell className="text-right tabular-nums">{formatCents(activity.cents)}</TableCell>
                  </>
                ) : (
                  <TableCell colSpan={6} className="text-muted-foreground">
                    Not heard yet
                  </TableCell>
                )}
              </TableRow>
            );
          })}
        </TableBody>
      </Table>
    </Card>
  );
}

function WhoSticksTogether({ members, msWith }: { members: Activity[]; msWith: (a: string, b: string) => number }) {
  const people = new Map(members.map((member) => [member.id, member]));
  const lines = members.map(({ id, name }) => ({ key: id, label: name }));
  return (
    <ChartCard title="Who sticks together" description="Which part of their time the person on the left spends at the same place as each of the others.">
      <HeatGrid
        title="Member"
        rows={lines}
        columns={lines}
        cell={(row, column) => {
          const [one, other] = [people.get(row), people.get(column)];
          if (!one || !other || one === other) return { heat: 0, text: "", tip: one?.name };
          const ms = msWith(row, column);
          const share = Math.min(1, ms / one.ms);
          return {
            heat: share,
            text: formatPercent(share),
            tip: (
              <>
                <div>
                  <span className="font-semibold">{formatDuration(ms)}</span> <span className="text-muted-foreground">with {other.name}</span>
                </div>
                <div className="text-muted-foreground">
                  {formatPercent(share)} of {one.name}’s time
                </div>
              </>
            ),
          };
        }}
      />
      <GridLegend less="Never" more="Always" />
    </ChartCard>
  );
}

const OTHERS = "in other groups";

/** Says how it is in other groups, once there are any. */
const against = (start: string, others: string, rest: Activity[]) => (rest.length === 0 ? start : `${start}, ${others} ${OTHERS}`);

function Profile({ group, insights }: { group: Friends; insights: Insights }) {
  const { merchants, places, guests } = insights;
  const placeName = placeNamer(places);
  const members = guests.filter(({ id }) => group.members.includes(id));

  const { there, rest, company, usualCompany, spans } = useMemo(() => {
    const everyone = activitiesIn(insights, { day: undefined, part: undefined });
    const there = everyone.filter(({ id }) => group.members.includes(id));
    const others = insights.groups
      .filter(({ id }) => id !== group.id)
      .map(({ members }) => everyone.filter(({ id, ms }) => ms > 0 && members.includes(id)))
      .filter(({ length }) => length > 1);
    return {
      there,
      rest: everyone.filter((activity) => activity.groups.length > 0 && !there.includes(activity)),
      company: togetherness(there),
      usualCompany: mean(others.map((members) => togetherness(members).share)),
      spans: gatherings(there.filter(({ ms }) => ms > 0), placeNamer(insights.places)),
    };
  }, [insights, group]);

  const header = (
    <>
      <BackLink />
      <PageHeader title={group.name} description={about(members)} />
    </>
  );
  const heard = there.filter(({ ms }) => ms > 0);
  const table = <Members members={members} there={there} company={heard.length > 1 ? company.shareOf : undefined} placeName={placeName} />;
  if (there.length === 0) {
    return (
      <>
        {header}
        <Card className="mb-3">
          <EmptyState icon={Footprints} title="Not here yet" description="Where they go and what they buy shows up here once a basestation hears their bracelets." />
        </Card>
        {table}
      </>
    );
  }

  const marks = there.flatMap(({ name, purchases }) =>
    toMarks(purchases, merchants, ({ at, cents, lines }, merchant) => (
      <>
        <span className="font-semibold">{formatCents(cents)}</span>{" "}
        <span className="text-muted-foreground">
          by {name} at {merchant.name}, {formatClock(at)}
        </span>
        {lines.length > 0 && <div>{basketText(lines)}</div>}
      </>
    )),
  );
  const timeAt = places
    .map(({ id, name }) => ({
      id,
      label: name,
      value: average(heard, (member) => timeShareAt(member, id)),
      other: rest.length > 0 ? average(rest, (member) => timeShareAt(member, id)) : undefined,
    }))
    .filter(({ value }) => value > 0)
    .sort((a, b) => b.value - a.value);
  const bought = ranked(tally(there.flatMap(({ units }) => [...units])));
  const spent = sum(there.map(({ cents }) => cents));
  const [top] = timeAt;
  const legend = rest.length > 0 && (
    <div className="mt-4">
      <VersusLegend who={group.name} versus="Other groups" />
    </div>
  );

  const cards: ReactNode[] = [
    heard.length > 2 && <WhoSticksTogether key="together" members={heard} msWith={company.msWith} />,
    timeAt.length > 0 && (
      <ChartCard key="places" title="Where they spend their time" description="The average share of their time at each place.">
        <BarList limit={8} bars={timeAt} format={formatPercent} versus={OTHERS} />
        {legend}
      </ChartCard>
    ),
    bought.length > 0 && (
      <ChartCard key="items" title="What they buy" description="How many of each, per person.">
        <BarList
          limit={8}
          bars={bought.map(([item, units]) => ({
            label: item,
            value: units / there.length,
            other: rest.length > 0 ? average(rest, (member) => member.units.get(item) ?? 0) : undefined,
            note: `${formatCount(units)} in total`,
          }))}
          format={formatCount}
          versus={OTHERS}
        />
        {legend}
      </ChartCard>
    ),
  ].filter(Boolean);

  return (
    <>
      {header}
      <Stats>
        <Stat
          label="Time together"
          value={heard.length > 1 ? formatPercent(company.share) : "–"}
          hint={heard.length > 1 ? against("of their time there", formatPercent(usualCompany), rest) : "only one of them has been heard"}
        />
        <Stat
          label="Time there"
          value={heard.length > 0 ? formatDuration(average(heard, ({ ms }) => ms)) : "–"}
          hint={against("per person", formatDuration(average(rest, ({ ms }) => ms)), rest)}
        />
        <Stat
          label="Spent per person"
          value={formatCents(spent / there.length)}
          hint={rest.length === 0 ? `${formatCents(spent)} in total` : `${formatCents(average(rest, ({ cents }) => cents))} ${OTHERS}`}
        />
        <Stat label="Favorite place" value={top?.label ?? "–"} hint={top ? `${formatPercent(top.value)} of their time` : "not heard yet"} />
      </Stats>
      {spans.length + marks.length > 0 && (
        <JourneyCard
          title="Where the group was"
          description="Stronger where more of them were at the same time."
          className="mb-3"
          spans={spans}
          marks={marks}
          placeName={placeName}
          legend={heard.length > 1 && <StrengthLegend people={heard.length} />}
        />
      )}
      <div
        className={cn(
          "mb-3 grid gap-3",
          cards.length === 2 && "grid-cols-2",
          cards.length === 3 && "grid-cols-2 2xl:grid-cols-[minmax(0,1.3fr)_minmax(0,1fr)_minmax(0,1fr)] [&>:first-child]:col-span-2 2xl:[&>:first-child]:col-span-1",
        )}
      >
        {cards}
      </div>
      {table}
    </>
  );
}

export function Group() {
  const { id } = useParams();
  const insights = useApi(loadInsights);

  if (insights.status === "loading") {
    return (
      <>
        <BackLink />
        <Loading className="mb-8">
          <Skeleton className="h-8 w-56" />
          <Skeleton className="mt-3 h-4 w-80" />
        </Loading>
        <StatsSkeleton labels={["Time together", "Time there", "Spent per person", "Favorite place"]} />
        <Loading className="grid gap-3">
          <Skeleton className="h-96 rounded-xl" />
          <Skeleton className="h-72 rounded-xl" />
        </Loading>
      </>
    );
  }
  const group = insights.status === "ready" ? insights.data.groups.find((group) => group.id === Number(id)) : undefined;
  if (insights.status === "ready" && group) return <Profile key={id} group={group} insights={insights.data} />;
  return (
    <>
      <BackLink />
      <Card>
        {insights.status === "error" ? (
          <EmptyState icon={TriangleAlert} title="Couldn't load this group" description="The API didn't answer. This page tries again every 30 seconds." />
        ) : (
          <EmptyState icon={UsersRound} title="No such group" description="This event has no group with this number." />
        )}
      </Card>
    </>
  );
}
