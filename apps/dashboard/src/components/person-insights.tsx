import { Link } from "react-router";
import { BarList, VersusLegend } from "@/components/charts";
import { ChartCard } from "@/components/insight-charts";
import { basketText, formatSpan, JourneyCard, toMarks } from "@/components/journey-card";
import { Card } from "@/components/ui/card";
import { Loading, Skeleton } from "@/components/ui/skeleton";
import { NOT_GIVEN } from "@/lib/audience";
import { formatCents, formatClock, formatCount, formatDuration, formatPercent } from "@/lib/format";
import { activitiesIn, average, GUEST_TYPES, guestType, quantile, ranked, shareOf, type Activity, type Insights } from "@/lib/insights";
import { describe, insightsUrl } from "@/lib/insights-view";
import { cn } from "@/lib/utils";

/** With fewer people to compare with, one of them would say too much. */
const MIN_PEERS = 12;

/** Whom someone is compared with. */
export interface Peers {
  /** In a sentence: "women aged 20–24". */
  label: string;
  people: Activity[];
}

/** What someone did, and what others like them did. */
export interface Standing {
  me: Activity;
  everyone: Activity[];
  /** Undefined while there are too few other people. */
  peers: Peers | undefined;
}

/** Undefined for someone who was never heard and never paid. */
export function standingOf(insights: Insights, id: string): Standing | undefined {
  const everyone = activitiesIn(insights, { day: undefined, part: undefined });
  const me = everyone.find((activity) => activity.id === id);
  if (!me) return undefined;
  const others = everyone.filter((activity) => activity !== me);
  const { ageBand, gender } = me.segment;
  const alike = others.filter(({ segment }) => segment.ageBand === ageBand && segment.gender === gender);
  if (ageBand !== NOT_GIVEN && gender !== NOT_GIVEN && alike.length >= MIN_PEERS) {
    return { me, everyone, peers: { label: describe({ age: [ageBand], gender: [gender] }), people: alike } };
  }
  return { me, everyone, peers: others.length >= MIN_PEERS ? { label: "everyone else", people: others } : undefined };
}

interface Measure {
  label: string;
  of: (activity: Activity) => number;
  format: (value: number) => string;
  /** Whole numbers, so that every column of the chart covers as many of them. */
  isCount?: boolean;
  /** Before "than 82% of them". */
  more: string;
  less: string;
  same: string;
}

/** Only says something about people whose bracelet has been heard. */
const BEING_THERE: Measure[] = [
  { label: "Time there", of: ({ ms }) => ms, format: formatDuration, more: "Stays longer", less: "Stays shorter", same: "Stays about as long as most of them" },
  { label: "Places visited", of: ({ msAt }) => msAt.size, format: formatCount, isCount: true, more: "Goes to more places", less: "Goes to fewer places", same: "Goes to as many places as most of them" },
];

const PAYING: Measure[] = [
  { label: "Spent", of: ({ cents }) => cents, format: formatCents, more: "Spends more", less: "Spends less", same: "Spends about as much as most of them" },
  { label: "Payments", of: ({ purchases }) => purchases.length, format: formatCount, isCount: true, more: "Pays more often", less: "Pays less often", same: "Pays about as often as most of them" },
];

const MOST_COLUMNS = 14;

function Rank({ measure: { label, of, format, isCount, more, less, same }, me, peers }: { measure: Measure; me: Activity; peers: Activity[] }) {
  const value = of(me);
  const [below, above] = [shareOf(peers, (peer) => of(peer) < value), shareOf(peers, (peer) => of(peer) > value)];
  const ofThem = (share: number) => (share > 0.995 ? "all of them" : `${formatPercent(share)} of them`);
  const values = peers.map(of);
  const usual = format(quantile(values, 0.5));
  const standing = format(value) === usual ? same : below >= 0.5 ? `${more} than ${ofThem(below)}` : above >= 0.5 ? `${less} than ${ofThem(above)}` : same;
  const most = Math.max(value, ...values) || 1;
  const width = isCount ? Math.ceil((most + 1) / MOST_COLUMNS) : most / MOST_COLUMNS;
  const columnOf = (value: number) => Math.min(MOST_COLUMNS - 1, Math.floor(value / width));
  const counts = new Array<number>(columnOf(most) + 1).fill(0);
  for (const value of values) counts[columnOf(value)]!++;
  const highest = Math.max(...counts);
  return (
    <div className="flex flex-col border-l pl-5 first:border-l-0 first:pl-0">
      <dt className="text-xs text-muted-foreground">{label}</dt>
      <dd className="mt-1 mb-3 min-h-[2lh] text-sm font-medium text-balance">{standing}</dd>
      <dd aria-hidden className="mt-auto flex h-12 items-end gap-0.5 border-b">
        {counts.map((count, i) => {
          const isHere = i === columnOf(value);
          return (
            <span
              key={i}
              className={cn("flex-1 rounded-t-[2px]", isHere ? "bg-primary" : "bg-input/50")}
              style={{ height: count === 0 && !isHere ? 0 : `max(3px, ${(count / highest) * 100}%)` }}
            />
          );
        })}
      </dd>
      <dd className="mt-2 text-xs text-muted-foreground tabular-nums">
        <span className="font-semibold text-foreground">{format(value)}</span>, usually {usual}
      </dd>
    </div>
  );
}

/** What kind of guest they are, and where they stand among others like them. */
export function Comparison({ standing: { me, everyone, peers } }: { standing: Standing }) {
  if (!peers) return null;
  const alike = everyone.filter(({ type }) => type === me.type).length;
  return (
    <ChartCard
      title={`Compared with ${peers.label}`}
      description={`Where they stand among ${formatCount(peers.people.length)} other people. The colored column is where they are.`}
      className="mb-3"
    >
      <dl className="grid auto-cols-fr grid-flow-col gap-5">
        {me.ms > 0 && (
          <div className="flex flex-col">
            <dt className="text-xs text-muted-foreground">Type of guest</dt>
            <dd className="mt-1">
              <Link
                to={insightsUrl({ type: [me.type] })}
                className="rounded-sm text-xl font-extrabold tracking-tight outline-none [font-stretch:120%] hover:text-primary hover:underline focus-visible:ring-2 focus-visible:ring-ring"
              >
                {guestType(me.type)}
              </Link>
            </dd>
            <dd className="mt-2 text-sm text-pretty text-muted-foreground">{GUEST_TYPES.find(({ type }) => type === me.type)?.meaning}.</dd>
            <dd className="mt-auto pt-2 text-xs text-muted-foreground tabular-nums">{formatPercent(alike / everyone.length)} of all guests are like this</dd>
          </div>
        )}
        {[...(me.ms > 0 ? BEING_THERE : []), ...PAYING].map((measure) => (
          <Rank key={measure.label} measure={measure} me={me} peers={peers.people} />
        ))}
      </dl>
    </ChartCard>
  );
}

/** Their days from place to place, next to what they bought. */
export function JourneyAndTaste({ standing: { me, peers }, insights, placeName }: { standing: Standing; insights: Insights; placeName: (id: number) => string }) {
  const bought = ranked(me.units);
  const hasJourney = me.stays.length > 0;
  return (
    <div className={cn("mb-3 grid gap-3", hasJourney && bought.length > 0 && "xl:grid-cols-[minmax(0,1fr)_26rem]")}>
      {hasJourney && (
        <JourneyCard
          title="Journey"
          description="From place to place, through one day."
          placeName={placeName}
          spans={me.stays.map(({ placeId, from, to, ms }) => ({
            placeId,
            from,
            to,
            tip: (
              <>
                <span className="font-semibold">{placeName(placeId)}</span>{" "}
                <span className="text-muted-foreground">
                  {formatSpan(from, to)}, {formatDuration(ms)}
                </span>
              </>
            ),
          }))}
          marks={toMarks(me.purchases, insights.merchants, ({ at, cents, lines }, merchant) => (
            <>
              <span className="font-semibold">{formatCents(cents)}</span>{" "}
              <span className="text-muted-foreground">
                at {merchant.name}, {formatClock(at)}
              </span>
              {lines.length > 0 && <div>{basketText(lines)}</div>}
            </>
          ))}
        />
      )}
      {bought.length > 0 && (
        <ChartCard title="What they buy" description={peers ? `How many of each, against the average for ${peers.label}.` : "How many of each."}>
          <BarList
            limit={8}
            versus={`on average for ${peers?.label}`}
            bars={bought.map(([item, units]) => ({
              label: item,
              value: units,
              other: peers && average(peers.people, (peer) => peer.units.get(item) ?? 0),
              note: `${formatCents(me.centsOn.get(item) ?? 0)} in total`,
            }))}
            format={formatCount}
          />
          {peers && (
            <div className="mt-4">
              <VersusLegend who={me.name} versus={`Average for ${peers.label}`} />
            </div>
          )}
        </ChartCard>
      )}
    </div>
  );
}

export function PersonInsightsSkeleton() {
  return (
    <Loading className="mb-3 grid gap-3">
      <Card className="px-5">
        <Skeleton className="h-3.5 w-56" />
        <div className="grid grid-cols-5 gap-5">
          {Array.from({ length: 5 }, (_, i) => (
            <Skeleton key={i} className="h-36" />
          ))}
        </div>
      </Card>
      <Skeleton className="h-80 rounded-xl" />
    </Loading>
  );
}
