import { useState, type ReactNode } from "react";
import { Button } from "@/components/ui/button";
import { Rolling } from "@/components/ui/rolling";
import { formatCount, formatPercent } from "@/lib/format";
import { useSlidingOrder } from "@/lib/motion";
import { cn } from "@/lib/utils";

export interface Bar {
  /** Needed when labels can repeat. */
  id?: number | string;
  label: string;
  value: number;
  /** Drawn in gray: the bucket for people who didn't answer. */
  unknown?: boolean;
  /** The value of whoever these people are compared with, drawn as a line across. */
  other?: number;
  /** One more line in the tooltip. */
  note?: string;
}

interface ChartProps {
  bars: Bar[];
  /** What the values add up to, for the share in the tooltip. Leave it out when the values are shares themselves. */
  total?: number;
  format?: (value: number) => string;
  /** What `other` is, such as "everyone else". */
  versus?: string;
  /** Makes the bars buttons. */
  onPick?: (bar: Bar) => void;
}

const lift = "group-hover:brightness-115 group-focus-visible:brightness-115";
const mark = cn("bg-primary", lift);
const unknownMark = cn("bg-input", lift);

/** Shows while its `group` is under the pointer or has the focus. */
export function Tip({ className, children }: { className?: string; children: ReactNode }) {
  return (
    <div
      role="tooltip"
      className={cn(
        "pointer-events-none absolute z-20 hidden rounded-md border bg-popover px-2.5 py-1.5 text-left text-xs font-normal whitespace-nowrap shadow-lg group-hover:block group-focus-visible:block group-has-focus-visible:block",
        className,
      )}
    >
      {children}
    </div>
  );
}

function Tooltip({ bar, total, format, versus, className }: Omit<ChartProps, "bars" | "onPick"> & Required<Pick<ChartProps, "format">> & { bar: Bar; className?: string }) {
  return (
    <Tip className={className}>
      <span className="font-semibold">{format(bar.value)}</span>{" "}
      <span className="text-muted-foreground">
        {bar.label}
        {total !== undefined && `, ${formatPercent(total === 0 ? 0 : bar.value / total)}`}
      </span>
      {bar.other !== undefined && (
        <div>
          <span className="font-semibold">{format(bar.other)}</span> <span className="text-muted-foreground">{versus}</span>
        </div>
      )}
      {bar.note && <div className="text-muted-foreground">{bar.note}</div>}
    </Tip>
  );
}

/** Covers the mark that it's in. */
function Pick({ bar, onPick }: { bar: Bar; onPick: NonNullable<ChartProps["onPick"]> }) {
  return (
    <button
      type="button"
      aria-label={bar.label}
      className="absolute inset-0 z-10 cursor-pointer rounded-sm outline-none focus-visible:ring-2 focus-visible:ring-ring"
      onClick={() => onPick(bar)}
    />
  );
}

const highest = (bars: Bar[]) => Math.max(...bars.flatMap(({ value, other = 0 }) => [value, other])) || 1;

/** What the lines across the bars are. */
export function VersusLegend({ who, versus }: { who: string; versus: string }) {
  return (
    <p className="flex flex-wrap items-center gap-x-4 gap-y-1 text-xs text-muted-foreground">
      <span className="flex items-center gap-1.5">
        <span aria-hidden className="h-2.5 w-4 rounded-r-[3px] bg-primary" /> {who}
      </span>
      <span className="flex items-center gap-1.5">
        <span aria-hidden className="h-3.5 w-0.5 bg-foreground" /> {versus}
      </span>
    </p>
  );
}

const focusRing = "rounded-sm outline-none focus-visible:ring-1 focus-visible:ring-ring";

/** Columns for buckets with a natural order, such as ages. `dense` is for many of them: numbers on hover, and a label under every third. */
export function ColumnChart({ bars, total, format = formatCount, versus, onPick, dense = false }: ChartProps & { dense?: boolean }) {
  const max = highest(bars);
  return (
    <ol className="flex">
      {bars.map((bar, i) => (
        <li key={bar.label} tabIndex={onPick ? undefined : 0} className={cn("group relative min-w-0 flex-1", focusRing)}>
          {onPick && <Pick bar={bar} onPick={onPick} />}
          <Tooltip
            bar={bar}
            total={total}
            format={format}
            versus={versus}
            className={cn("bottom-full", i < bars.length / 4 ? "left-0" : i >= (bars.length * 3) / 4 ? "right-0" : "left-1/2 -translate-x-1/2")}
          />
          <div className={cn("relative flex flex-col items-center justify-end border-b", dense ? "h-40" : "h-52")}>
            {!dense && (
              <span className={cn("mb-1 px-1 text-sm font-semibold tabular-nums", bar.other !== undefined && "relative z-6 bg-card")}>
                <Rolling text={format(bar.value)} />
              </span>
            )}
            {bar.other !== undefined && (
              <span
                aria-hidden
                className="absolute inset-x-0 z-5 h-0.5 bg-foreground ring-1 ring-card transition-[bottom] duration-700 ease-(--ease-out-soft)"
                style={{ bottom: `${(bar.other / max) * 85}%` }}
              />
            )}
            <div
              className={cn(
                dense ? "w-[calc(100%-2px)]" : "w-[calc(100%-0.375rem)]",
                "shrink-0 origin-bottom rounded-t-[4px] transition-[height,scale] duration-700 ease-(--ease-out-soft) starting:scale-y-0",
                bar.unknown ? unknownMark : mark,
              )}
              style={{ height: `${(bar.value / max) * 85}%`, transitionDelay: `${i * 40}ms` }}
            />
          </div>
          <div className={cn("pt-2 text-center text-xs text-muted-foreground", dense ? "h-6 whitespace-nowrap" : "text-balance")}>
            {(!dense || i % 3 === 0) && bar.label}
          </div>
        </li>
      ))}
    </ol>
  );
}

/** Horizontal bars in the order given; anything past `limit` is behind a button. `stacked` puts long labels above their bar. */
export function BarList({ bars, total, format = formatCount, versus, onPick, limit = Infinity, stacked = false, onPoint }: ChartProps & {
  limit?: number;
  stacked?: boolean;
  /** Gets the bar under the pointer or focus, then undefined. */
  onPoint?: (bar: Bar | undefined) => void;
}) {
  const [expanded, setExpanded] = useState(false);
  const list = useSlidingOrder();
  const max = highest(bars);
  const shown = expanded ? bars : bars.slice(0, limit);
  return (
    <>
      <ol ref={list} className="relative grid gap-1">
        {shown.map((bar) => (
          <li
            key={bar.id ?? bar.label}
            data-key={bar.id ?? bar.label}
            tabIndex={onPick ? undefined : 0}
            onPointerEnter={() => onPoint?.(bar)}
            onPointerLeave={() => onPoint?.(undefined)}
            onFocus={() => onPoint?.(bar)}
            onBlur={() => onPoint?.(undefined)}
            className={cn(
              "group relative grid items-center gap-x-3 py-1 text-sm [anchor-name:--bar] [anchor-scope:--bar]",
              stacked ? "grid-cols-[1fr_auto]" : "grid-cols-[8rem_1fr_auto]",
              focusRing,
            )}
          >
            {onPick && <Pick bar={bar} onPick={onPick} />}
            <span className={cn("truncate", stacked && "col-span-2", onPick && "group-hover:text-primary")}>{bar.label}</span>
            <span className="relative h-3">
              {bar.other !== undefined && (
                <span
                  aria-hidden
                  className="absolute -inset-y-1 z-5 w-0.5 -translate-x-1/2 bg-foreground ring-1 ring-card transition-[left] duration-700 ease-(--ease-out-soft)"
                  style={{ left: `${(bar.other / max) * 100}%` }}
                />
              )}
              <span
                className={cn(
                  "block h-full origin-left rounded-r-[4px] transition-[width,scale] duration-700 ease-(--ease-out-soft) starting:scale-x-0",
                  bar.unknown ? unknownMark : mark,
                )}
                style={{ width: `${(bar.value / max) * 100}%` }}
              />
            </span>
            <span className="flex min-w-8 justify-end tabular-nums">
              <Rolling text={format(bar.value)} />
            </span>
            {/* Fixed, so that a list that scrolls doesn't cut it off. */}
            <Tooltip
              bar={bar}
              total={total}
              format={format}
              versus={versus}
              className={cn(
                "fixed [position-anchor:--bar]",
                stacked ? "top-[anchor(bottom)] left-[anchor(left)]" : "bottom-[anchor(top)] left-[calc(anchor(left)+8rem)]",
              )}
            />
          </li>
        ))}
      </ol>
      {bars.length > limit && (
        <Button variant="ghost" size="sm" className="mt-2 -ml-3" onClick={() => setExpanded(!expanded)}>
          {expanded ? "Show fewer" : `Show all ${bars.length}`}
        </Button>
      )}
    </>
  );
}
