import { useState } from "react";
import { Button } from "@/components/ui/button";
import { Rolling } from "@/components/ui/rolling";
import { useSlidingOrder } from "@/lib/motion";
import { cn } from "@/lib/utils";

export interface Bar {
  /** Needed when labels can repeat. */
  id?: number | string;
  label: string;
  value: number;
  /** Drawn in gray: the bucket for people who didn't answer. */
  unknown?: boolean;
}

interface ChartProps {
  bars: Bar[];
  /** What the values add up to, for the share in the tooltip. */
  total: number;
  format?: (value: number) => string;
}

const formatCount = (value: number) => value.toLocaleString("en");

const percent = new Intl.NumberFormat("en", { style: "percent", maximumFractionDigits: 0 });

const lift = "group-hover:brightness-115 group-focus-visible:brightness-115";
const mark = cn("bg-primary", lift);
const unknownMark = cn("bg-input", lift);

function Tooltip({ bar, total, format, className }: { bar: Bar; className?: string } & Required<Omit<ChartProps, "bars">>) {
  return (
    <div
      role="tooltip"
      className={cn(
        "pointer-events-none absolute z-10 hidden rounded-md border bg-popover px-2.5 py-1.5 text-xs whitespace-nowrap shadow-lg group-hover:block group-focus-visible:block",
        className,
      )}
    >
      <span className="font-semibold">{format(bar.value)}</span>{" "}
      <span className="text-muted-foreground">
        {bar.label}, {percent.format(total === 0 ? 0 : bar.value / total)}
      </span>
    </div>
  );
}

const focusRing = "rounded-sm outline-none focus-visible:ring-1 focus-visible:ring-ring";

/** Columns for buckets with a natural order, such as ages. */
export function ColumnChart({ bars, total, format = formatCount }: ChartProps) {
  const max = Math.max(1, ...bars.map((bar) => bar.value));
  return (
    <ol className="flex">
      {bars.map((bar, i) => (
        <li key={bar.label} tabIndex={0} className={cn("group relative min-w-0 flex-1", focusRing)}>
          <Tooltip bar={bar} total={total} format={format} className="bottom-full left-1/2 -translate-x-1/2" />
          <div className="flex h-52 flex-col items-center justify-end border-b">
            <span className="mb-1.5 text-sm font-semibold tabular-nums">
              <Rolling text={format(bar.value)} />
            </span>
            <div
              className={cn(
                "w-[calc(100%-0.375rem)] shrink-0 origin-bottom rounded-t-[4px] transition-[height,scale] duration-700 ease-(--ease-out-soft) starting:scale-y-0",
                bar.unknown ? unknownMark : mark,
              )}
              style={{ height: `${(bar.value / max) * 85}%`, transitionDelay: `${i * 40}ms` }}
            />
          </div>
          <div className="pt-2 text-center text-xs text-balance text-muted-foreground">{bar.label}</div>
        </li>
      ))}
    </ol>
  );
}

/** Horizontal bars in the order given; anything past `limit` is behind a button. `stacked` puts long labels above their bar. */
export function BarList({ bars, total, format = formatCount, limit = Infinity, stacked = false, onPoint }: ChartProps & {
  limit?: number;
  stacked?: boolean;
  /** Gets the bar under the pointer or focus, then undefined. */
  onPoint?: (bar: Bar | undefined) => void;
}) {
  const [expanded, setExpanded] = useState(false);
  const list = useSlidingOrder();
  const max = Math.max(1, ...bars.map((bar) => bar.value));
  const shown = expanded ? bars : bars.slice(0, limit);
  return (
    <>
      <ol ref={list} className="relative grid gap-1">
        {shown.map((bar) => (
          <li
            key={bar.id ?? bar.label}
            data-key={bar.id ?? bar.label}
            tabIndex={0}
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
            <span className={cn("truncate", stacked && "col-span-2")}>{bar.label}</span>
            <span className="h-3">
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
