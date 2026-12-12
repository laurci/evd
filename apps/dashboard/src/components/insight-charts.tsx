import type { ReactNode } from "react";
import { Link } from "react-router";
import { Avatar } from "@/components/avatar";
import { Tip } from "@/components/charts";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { NOT_GIVEN, ONE_OF } from "@/lib/audience";
import type { Finding } from "@/lib/findings";
import { formatClock } from "@/lib/format";
import type { Activity } from "@/lib/insights";
import { cn } from "@/lib/utils";

export function ChartCard({ title, description, tools, className, children }: {
  title: string;
  description: ReactNode;
  /** Goes to the right of the title. */
  tools?: ReactNode;
  className?: string;
  children: ReactNode;
}) {
  return (
    <Card className={className}>
      <div className="flex flex-wrap items-start justify-between gap-x-4 gap-y-3 pr-5">
        <CardHeader>
          <CardTitle>{title}</CardTitle>
          <CardDescription>{description}</CardDescription>
        </CardHeader>
        {tools}
      </div>
      <CardContent>{children}</CardContent>
    </Card>
  );
}

export function SectionTitle({ title, description, children }: { title: string; description: string; children?: ReactNode }) {
  return (
    <div className="mt-10 mb-4 flex flex-wrap items-end justify-between gap-4">
      <div>
        <h2 className="text-xl font-extrabold tracking-tight [font-stretch:120%]">{title}</h2>
        <p className="mt-1 text-sm text-muted-foreground">{description}</p>
      </div>
      {children}
    </div>
  );
}

/** Those who do the most of something, with a link to each. */
export function TopPeople({ people, of, format, limit = 8 }: { people: Activity[]; of: (person: Activity) => number; format: (value: number) => string; limit?: number }) {
  const most = [...people].sort((a, b) => of(b) - of(a) || a.name.localeCompare(b.name));
  return (
    <ol className="-my-2 divide-y text-sm">
      {most.slice(0, limit).map((person) => (
        <li key={person.id} className="flex items-center justify-between gap-3 py-2">
          <Avatar name={person.name} photoId={person.photoId} className="-my-1" />
          <span className="min-w-0 flex-1 truncate">
            <Link to={`/users/${person.id}`} className="rounded-sm outline-none hover:text-primary hover:underline focus-visible:ring-2 focus-visible:ring-ring">
              {person.name}
            </Link>
            <span className="ml-2 text-xs text-muted-foreground">
              {[person.segment.age, ONE_OF.get(person.segment.gender)?.toLowerCase(), person.segment.country !== NOT_GIVEN && person.segment.country].filter(Boolean).join(", ")}
            </span>
          </span>
          <span className="shrink-0 font-semibold tabular-nums">{format(of(person))}</span>
        </li>
      ))}
    </ol>
  );
}

/** One out of a few, side by side. */
export function Choice<T extends string>({ label, options, value, onChange }: {
  label: string;
  options: readonly { value: T; label: string }[];
  value: T;
  onChange: (value: T) => void;
}) {
  return (
    <div role="group" aria-label={label} className="flex shrink-0 rounded-md border p-0.5">
      {options.map((option) => (
        <button
          key={option.value}
          type="button"
          aria-pressed={value === option.value}
          className={cn(
            "h-6.5 rounded-sm px-2.5 text-xs whitespace-nowrap text-muted-foreground outline-none transition-colors hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring",
            value === option.value && "bg-primary font-medium text-primary-foreground hover:text-primary-foreground",
          )}
          onClick={() => onChange(option.value)}
        >
          {option.label}
        </button>
      ))}
    </div>
  );
}

export interface GridLine {
  key: string;
  label: string;
  /** In small print after the label. */
  note?: string;
}

export interface GridCell {
  /** From 0 to 1, or from -1 when `compared`. */
  heat: number;
  /** In the cell, or only for screen readers when `dense`. */
  text: string;
  tip: ReactNode;
}

/** More than average is the heatmap's orange, less is blue. Both are far enough apart for people who are colorblind. */
const MORE = "#e0833c";
const LESS = "#6f80e0";
/** So that the numbers stay readable on the strongest cells. */
const STRONGEST = 70;

function cellColor(heat: number, compared: boolean): string {
  const color = compared ? (heat < 0 ? LESS : MORE) : "var(--primary)";
  return `color-mix(in oklab, ${color} ${Math.round(Math.min(1, Math.abs(heat)) * STRONGEST)}%, var(--secondary))`;
}

/** From this many standard errors on, a difference gets its full color. */
const CLEAR = 2;

/** How much more or less than usual, for a cell that is `compared`: twice as much is as strong as half, and paler the likelier it's a coincidence. */
export function heatOf(value: number, usual: number, z: number): number {
  if (usual === 0) return 0;
  const strength = value === 0 ? -1 : Math.max(-1, Math.min(1, Math.log2(value / usual) / 1.5));
  return strength * Math.min(1, Math.abs(z) / CLEAR);
}

export function GridLegend({ compared = false, less, more }: { compared?: boolean; less: string; more: string }) {
  return (
    <div className="mt-3 flex items-center justify-end gap-2 text-xs text-muted-foreground">
      {less}
      <span aria-hidden className="flex gap-0.5">
        {(compared ? [-1, -0.5, 0, 0.5, 1] : [0, 0.25, 0.5, 0.75, 1]).map((heat) => (
          <span key={heat} className="h-2.5 w-5 rounded-[2px]" style={{ background: cellColor(heat, compared) }} />
        ))}
      </span>
      {more}
    </div>
  );
}

/** A table whose cells are as strong as their values. */
export function HeatGrid({ title, rows, columns, cell, compared = false, dense = false, onPickRow, onPickColumn }: {
  /** What the rows are, above them. */
  title: string;
  rows: GridLine[];
  columns: GridLine[];
  cell: (row: string, column: string) => GridCell;
  /** Whether the heat is about more or less than usual. */
  compared?: boolean;
  /** For many narrow columns: no numbers, and a label above every third. */
  dense?: boolean;
  onPickRow?: (key: string) => void;
  onPickColumn?: (key: string) => void;
}) {
  const head = (line: GridLine, onPick: ((key: string) => void) | undefined) =>
    onPick ? (
      <button type="button" className="rounded-sm text-left outline-none hover:text-primary focus-visible:ring-2 focus-visible:ring-ring" onClick={() => onPick(line.key)}>
        {line.label}
      </button>
    ) : (
      line.label
    );
  return (
    <div className="overflow-x-auto">
      <table className="w-full table-fixed border-separate border-spacing-0.5 text-xs">
        <thead>
          <tr>
            <th className="w-36 pb-1 text-left align-bottom font-medium text-muted-foreground">{title}</th>
            {columns.map((column, i) => (
              <th key={column.key} className={cn("pb-1 align-bottom font-medium text-muted-foreground", dense ? "text-left whitespace-nowrap" : "px-0.5 text-center text-balance hyphens-auto")}>
                {dense && i % 3 > 0 ? <span className="sr-only">{column.label}</span> : head(column, onPickColumn)}
              </th>
            ))}
          </tr>
        </thead>
        <tbody>
          {rows.map((row) => (
            <tr key={row.key}>
              <th className="truncate pr-2 text-left text-sm font-normal">
                {head(row, onPickRow)}
                {row.note && <span className="ml-1.5 text-xs text-muted-foreground tabular-nums">{row.note}</span>}
              </th>
              {columns.map((column, i) => {
                const { heat, text, tip } = cell(row.key, column.key);
                return (
                  <td
                    key={column.key}
                    className="group relative h-8 rounded-[3px] text-center tabular-nums transition-colors duration-500 [anchor-name:--cell] [anchor-scope:--cell] hover:outline-2 hover:outline-foreground"
                    style={{ background: cellColor(heat, compared) }}
                  >
                    <span className={cn(dense && "sr-only")}>{text}</span>
                    <Tip className={cn("fixed bottom-[anchor(top)] mb-1 [position-anchor:--cell]", i < columns.length / 2 ? "left-[anchor(left)]" : "right-[anchor(right)]")}>{tip}</Tip>
                  </td>
                );
              })}
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}

const HOUR = 3_600_000;

/** Who was where and when: a lane for every place, in the order given, and the hours from left to right. */
export function Journey({ lanes, spans, marks = [] }: {
  lanes: { id: number; label: string }[];
  /** `strength` is from 0 to 1, for when only some of the people were there. */
  spans: { lane: number; from: Date; to: Date; strength?: number; tip: ReactNode }[];
  /** Moments, such as payments. */
  marks?: { lane: number; at: Date; tip: ReactNode }[];
}) {
  const times = [...spans.flatMap(({ from, to }) => [from, to]), ...marks.map(({ at }) => at)].map((at) => at.getTime());
  const start = Math.floor(Math.min(...times) / HOUR) * HOUR;
  const end = Math.ceil(Math.max(...times) / HOUR) * HOUR;
  const at = (time: Date | number) => `${((Number(time) - start) / (end - start)) * 100}%`;
  const hours = Array.from({ length: (end - start) / HOUR + 1 }, (_, i) => start + i * HOUR);
  const every = Math.ceil(hours.length / 12);
  return (
    <div className="grid grid-cols-[8rem_1fr] gap-x-3 text-sm">
      {lanes.map(({ id, label }) => (
        <div key={id} className="contents">
          <span className="truncate leading-7">{label}</span>
          <div className="relative border-b" style={{ backgroundImage: "linear-gradient(to right, var(--border) 1px, transparent 1px)", backgroundSize: `${(every * HOUR * 100) / (end - start)}% 100%` }}>
            {spans.filter(({ lane }) => lane === id).map(({ from, to, strength = 1, tip }) => (
              <span key={`${from.getTime()}`} tabIndex={0} className="group absolute inset-y-1 rounded-[3px] outline-none focus-visible:ring-2 focus-visible:ring-ring" style={{ left: at(from), width: `max(3px, calc(${((to.getTime() - from.getTime()) / (end - start)) * 100}% - 1px))` }}>
                <span className="block size-full rounded-[3px] bg-primary group-hover:brightness-115" style={{ opacity: 0.2 + strength * 0.8 }} />
                <Tip className={cn("bottom-full mb-1", from.getTime() < (start + end) / 2 ? "left-0" : "right-0")}>{tip}</Tip>
              </span>
            ))}
            {marks.filter(({ lane }) => lane === id).map(({ at: moment, tip }, i) => (
              <span key={`${moment.getTime()} ${i}`} tabIndex={0} className="group absolute inset-y-0 z-10 grid w-6 -translate-x-1/2 place-items-center rounded-sm outline-none focus-visible:ring-2 focus-visible:ring-ring" style={{ left: at(moment) }}>
                <span className="size-2.5 rotate-45 bg-highlight ring-2 ring-card" />
                <Tip className={cn("bottom-full mb-1", moment.getTime() < (start + end) / 2 ? "left-0" : "right-0")}>{tip}</Tip>
              </span>
            ))}
          </div>
        </div>
      ))}
      <div aria-hidden className="relative col-start-2 mt-1 h-4 text-xs text-muted-foreground tabular-nums">
        {hours.filter((_, i) => i % every === 0).map((hour) => (
          <span key={hour} className={cn("absolute", hour === end ? "-translate-x-full" : hour > start && "-translate-x-1/2")} style={{ left: at(hour) }}>
            {formatClock(new Date(hour))}
          </span>
        ))}
      </div>
    </div>
  );
}

/** What stands out about whom, as sentences with a bar each. */
export function Findings({ findings, versus, onPick }: {
  findings: Finding[];
  /** Whom they're compared with. */
  versus: string;
  onPick?: (finding: Finding) => void;
}) {
  return (
    <ul className="grid gap-3 md:grid-cols-2 xl:grid-cols-3">
      {findings.map((finding) => {
        const { crew, trait, value, others } = finding;
        const most = Math.max(value, others) || 1;
        return (
          <li key={`${crew.label} ${trait.id}`} className="group relative flex flex-col justify-between gap-4 rounded-xl border bg-card p-5 transition-colors has-[button:hover]:border-input">
            <p className="text-pretty text-muted-foreground">
              <span className="font-semibold text-foreground">{crew.label}</span> {trait.say(value / others)}.
            </p>
            <div className="grid grid-cols-[1fr_auto] items-center gap-x-4 gap-y-1 text-xs">
              <span className="relative h-2">
                <span className="block h-full rounded-r-[4px] bg-primary transition-[width] duration-700 ease-(--ease-out-soft) starting:w-0" style={{ width: `${(value / most) * 100}%` }} />
                <span aria-hidden className="absolute -inset-y-1 w-0.5 -translate-x-1/2 bg-foreground ring-1 ring-card" style={{ left: `${(others / most) * 100}%` }} />
              </span>
              <span className="text-sm font-semibold tabular-nums">{trait.format(value)}</span>
              <span className="col-span-2 text-muted-foreground tabular-nums">
                {trait.format(others)} for {versus}. {crew.people.length.toLocaleString("en")} people.
              </span>
            </div>
            {onPick && (
              <button type="button" aria-label={`Look at ${crew.label}`} className="absolute inset-0 rounded-xl outline-none focus-visible:ring-2 focus-visible:ring-ring" onClick={() => onPick(finding)} />
            )}
          </li>
        );
      })}
    </ul>
  );
}
