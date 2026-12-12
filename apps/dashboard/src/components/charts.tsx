import { useState } from "react";
import { Button } from "@/components/ui/button";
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
      {bars.map((bar) => (
        <li key={bar.label} tabIndex={0} className={cn("group relative min-w-0 flex-1", focusRing)}>
          <Tooltip bar={bar} total={total} format={format} className="bottom-full left-1/2 -translate-x-1/2" />
          <div className="flex h-52 flex-col items-center justify-end border-b">
            <span className="mb-1.5 text-xs tabular-nums">{format(bar.value)}</span>
            <div
              className={cn("w-6 max-w-full shrink-0 rounded-t-[4px]", bar.unknown ? unknownMark : mark)}
              style={{ height: `${(bar.value / max) * 85}%` }}
            />
          </div>
          <div className="pt-2 text-center text-xs text-balance text-muted-foreground">{bar.label}</div>
        </li>
      ))}
    </ol>
  );
}

/** Horizontal bars in the order given; anything past `limit` is behind a button. `stacked` puts long labels above their bar. */
export function BarList({ bars, total, format = formatCount, limit = Infinity, stacked = false }: ChartProps & {
  limit?: number;
  stacked?: boolean;
}) {
  const [expanded, setExpanded] = useState(false);
  const max = Math.max(1, ...bars.map((bar) => bar.value));
  const shown = expanded ? bars : bars.slice(0, limit);
  return (
    <>
      <ol className="grid gap-1">
        {shown.map((bar) => (
          <li
            key={bar.id ?? bar.label}
            tabIndex={0}
            className={cn(
              "group relative grid items-center gap-x-3 py-1 text-sm",
              stacked ? "grid-cols-[1fr_auto]" : "grid-cols-[8rem_1fr_auto]",
              focusRing,
            )}
          >
            <span className={cn("truncate", stacked && "col-span-2")}>{bar.label}</span>
            <span className="h-3">
              <span
                className={cn("block h-full rounded-r-[4px]", bar.unknown ? unknownMark : mark)}
                style={{ width: `${(bar.value / max) * 100}%` }}
              />
            </span>
            <span className="min-w-8 text-right tabular-nums">{format(bar.value)}</span>
            <Tooltip bar={bar} total={total} format={format} className={stacked ? "top-full left-0" : "bottom-full left-32"} />
          </li>
        ))}
      </ol>
      {bars.length > limit && (
        <Button variant="ghost" size="sm" className="mt-2 -ml-3 text-primary" onClick={() => setExpanded(!expanded)}>
          {expanded ? "Show fewer" : `Show all ${bars.length}`}
        </Button>
      )}
    </>
  );
}
