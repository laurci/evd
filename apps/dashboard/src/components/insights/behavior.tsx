import { useState, type PointerEvent } from "react";
import { useNavigate } from "react-router";
import { BarList, ColumnChart, VersusLegend } from "@/components/charts";
import { ChartCard } from "@/components/insight-charts";
import { SegmentGrid } from "@/components/insights/segment-grid";
import type { Slice } from "@/components/insights/slice";
import { formatCents, formatDuration, formatPercent } from "@/lib/format";
import { histogram } from "@/lib/histogram";
import { GUEST_TYPES, HOURS, guestType, hourLabel, peopleByHour, shareOf, type Activity } from "@/lib/insights";

const HOUR = 3_600_000;

/** How close the pointer has to be to someone, in pixels. */
const REACH = 24;

const ticks = (max: number, step: number) => Array.from({ length: Math.floor(max / step) + 1 }, (_, i) => i * step);

function stepFor(max: number): number {
  const power = 10 ** Math.floor(Math.log10(max || 1));
  return [0.2, 0.5, 1, 2].map((step) => step * power).find((step) => max / step <= 6) ?? power * 5;
}

/** Everyone by how long they stayed and how much they spent. Goes to the person that was picked. */
function People({ people, others }: { people: Activity[]; others: Activity[] }) {
  const navigate = useNavigate();
  const [near, setNear] = useState<Activity>();
  const all = [...others, ...people];
  const longest = Math.max(HOUR, ...all.map(({ ms }) => ms)) * 1.03;
  const most = Math.max(100, ...all.map(({ cents }) => cents)) * 1.05;
  const left = ({ ms }: Activity) => ms / longest;
  const top = ({ cents }: Activity) => 1 - cents / most;

  function find(event: PointerEvent<SVGSVGElement>) {
    const { x, y, width, height } = event.currentTarget.getBoundingClientRect();
    const distance = (activity: Activity) => Math.hypot(left(activity) * width - (event.clientX - x), top(activity) * height - (event.clientY - y));
    const closest = people.reduce<Activity | undefined>((best, each) => (!best || distance(each) < distance(best) ? each : best), undefined);
    setNear(closest && distance(closest) <= REACH ? closest : undefined);
  }

  return (
    <div className="grid grid-cols-[auto_1fr] gap-x-3">
      <div aria-hidden className="relative w-14 text-right text-xs text-muted-foreground tabular-nums">
        {ticks(most, stepFor(most)).map((cents) => (
          <span key={cents} className="absolute right-0 translate-y-1/2" style={{ bottom: `${(cents / most) * 100}%` }}>
            {(cents / 100).toLocaleString("en")}
          </span>
        ))}
      </div>
      <div className="relative h-80 border-b border-l">
        {ticks(most, stepFor(most)).slice(1).map((cents) => (
          <span key={cents} aria-hidden className="absolute inset-x-0 border-t" style={{ bottom: `${(cents / most) * 100}%` }} />
        ))}
        <svg
          role="img"
          aria-label={`${people.length} people by how long they stayed and how much they spent. The People tab lists them.`}
          className="absolute inset-0 size-full overflow-visible"
          style={{ cursor: near ? "pointer" : undefined }}
          onPointerMove={find}
          onPointerLeave={() => setNear(undefined)}
          onClick={() => near && navigate(`/users/${near.id}`)}
        >
          <rect width="100%" height="100%" fill="transparent" />
          {others.map((each) => (
            <circle key={each.id} cx={`${left(each) * 100}%`} cy={`${top(each) * 100}%`} r={3.5} className="fill-input opacity-40" />
          ))}
          {people.map((each) => (
            <circle key={each.id} cx={`${left(each) * 100}%`} cy={`${top(each) * 100}%`} r={4} className="fill-primary stroke-card" strokeWidth={1} />
          ))}
          {near && <circle cx={`${left(near) * 100}%`} cy={`${top(near) * 100}%`} r={7} className="fill-primary stroke-foreground" strokeWidth={2} />}
        </svg>
        {near && (
          <div
            className="pointer-events-none absolute z-20 rounded-md border bg-popover px-2.5 py-1.5 text-xs whitespace-nowrap shadow-lg"
            style={{ left: `${left(near) * 100}%`, top: `${top(near) * 100}%`, translate: `${left(near) > 0.7 ? "calc(-100% - 12px)" : "12px"} -50%` }}
          >
            <p className="font-semibold">{near.name}</p>
            <p className="text-muted-foreground">
              {formatDuration(near.ms)}, spent {formatCents(near.cents)}
            </p>
            <p className="text-muted-foreground">{guestType(near.type)}</p>
          </div>
        )}
      </div>
      <div aria-hidden className="relative col-start-2 mt-1 h-9 text-xs text-muted-foreground tabular-nums">
        {ticks(longest / HOUR, stepFor(longest / HOUR)).map((hours) => (
          <span key={hours} className="absolute -translate-x-1/2" style={{ left: `${((hours * HOUR) / longest) * 100}%` }}>
            {hours} h
          </span>
        ))}
        <span className="absolute right-0 bottom-0">Time there →</span>
      </div>
    </div>
  );
}

/** How these people move through the festival: what kind of guests they are, when they come and how long they stay. */
export function Behavior({ everyone, people, audience, others, who, versus, toggle }: Slice) {
  const compared = others && <div className="mt-4"><VersusLegend who={who} versus={versus} /></div>;
  const here = peopleByHour(people, everyone)();
  const there = others && peopleByHour(others, everyone)();
  return (
    <div className="grid gap-3 lg:grid-cols-2">
      <ChartCard title="Guest types" description="From where they spend their time, compared with the average guest. Pick one to see only them.">
        <BarList
          bars={GUEST_TYPES.map(({ type, meaning }) => ({
            label: type,
            value: shareOf(people, (activity) => activity.type === type),
            other: others && shareOf(others, (activity) => activity.type === type),
            note: meaning,
          }))}
          format={formatPercent}
          versus={versus}
          onPick={({ label }) => toggle("type", label)}
        />
        {compared}
      </ChartCard>
      <ChartCard title="When they're there" description="How many of them are there at each hour of an average day.">
        <ColumnChart
          dense
          bars={HOURS.map((hour, i) => ({ label: hourLabel(hour), value: (here[i] ?? 0) / people.length, other: there && others && (there[i] ?? 0) / Math.max(1, others.length) }))}
          format={formatPercent}
          versus={versus}
        />
        {compared}
      </ChartCard>
      <ChartCard
        title="Time and money"
        description="Every dot is a person. Pick one to see everything about them."
        className="lg:col-span-2"
        tools={
          others && (
            <p className="flex items-center gap-4 text-xs text-muted-foreground">
              <span className="flex items-center gap-1.5"><span aria-hidden className="size-2.5 rounded-full bg-primary" /> {who}</span>
              <span className="flex items-center gap-1.5"><span aria-hidden className="size-2.5 rounded-full bg-input opacity-60" /> {versus}</span>
            </p>
          )
        }
      >
        <People people={people} others={others ?? []} />
      </ChartCard>
      <SegmentGrid
        title="Which guest types each segment has"
        description="How many of each segment are of this type, against the average."
        people={people}
        audience={audience}
        without={["type"]}
        columns={GUEST_TYPES.map(({ type }) => ({
          key: type,
          label: type,
          trait: { of: (activity: Activity) => Number(activity.type === type), format: formatPercent },
        }))}
        onPick={toggle}
      />
      <ChartCard title="How long they stay" description="How many of them were there for this many hours in total.">
        <ColumnChart dense bars={histogram(people.map(({ ms }) => ms / HOUR), others?.map(({ ms }) => ms / HOUR), "Not seen")} format={formatPercent} versus={versus} />
        {compared}
      </ChartCard>
      <ChartCard title="How many places they go to" description="How many of them went to this many different places.">
        <ColumnChart
          dense
          bars={Array.from({ length: Math.max(...everyone.map(({ msAt }) => msAt.size)) + 1 }, (_, places) => ({
            label: String(places),
            value: shareOf(people, ({ msAt }) => msAt.size === places),
            other: others && shareOf(others, ({ msAt }) => msAt.size === places),
          }))}
          format={formatPercent}
          versus={versus}
        />
        {compared}
      </ChartCard>
    </div>
  );
}
