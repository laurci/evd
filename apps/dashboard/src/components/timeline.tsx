import type { ReactNode } from "react";
import { Loading, Skeleton } from "@/components/ui/skeleton";
import { formatClock } from "@/lib/format";
import { atMinute, busiestMinute, minutesOf } from "@/lib/history";
import type { Loadable } from "@/lib/use-api";

const HOURS_BETWEEN_LABELS = 3;

function summary(day: Date, crowd: Loadable<number[]>, onJump: (minute: number) => void): ReactNode {
  switch (crowd.status) {
    case "loading":
      return "Loading…";
    case "error":
      return "Couldn't load this day";
    case "ready": {
      const busiest = busiestMinute(crowd.data);
      const people = crowd.data[busiest] ?? 0;
      if (people === 0) return "Nobody all day";
      return (
        <button
          type="button"
          title="Go to this time"
          className="rounded-sm underline decoration-muted-foreground/50 underline-offset-4 outline-none hover:text-primary hover:decoration-current focus-visible:ring-2 focus-visible:ring-ring"
          onClick={() => onJump(busiest)}
        >
          Busiest at {formatClock(atMinute(day, busiest))}, with {people.toLocaleString("en")}
        </button>
      );
    }
  }
}

/** A whole day to drag through, with how many people were there at every minute. */
export function Timeline({ day, crowd, minute, tail, onMove }: {
  day: Date;
  /** How many people there were at every minute that has gone by. */
  crowd: Loadable<number[]>;
  minute: number;
  /** How many minutes before this one are on the map too. */
  tail: number;
  onMove: (minute: number) => void;
}) {
  const length = minutesOf(day);
  const peak = crowd.status === "ready" ? Math.max(1, ...crowd.data) : 1;
  const share = (minutes: number) => `${(minutes / length) * 100}%`;
  const hours = Array.from({ length: 24 / HOURS_BETWEEN_LABELS + 1 }, (_, i) => new Date(day.getFullYear(), day.getMonth(), day.getDate(), i * HOURS_BETWEEN_LABELS));

  return (
    <section aria-labelledby="timeline" className="mb-5">
      <div className="mb-3 flex justify-between text-sm leading-5">
        <h2 id="timeline" className="font-medium">
          People near a place
        </h2>
        <p className="text-muted-foreground tabular-nums">{summary(day, crowd, onMove)}</p>
      </div>
      {crowd.status === "loading" && (
        <Loading>
          <Skeleton className="h-14" />
        </Loading>
      )}
      {crowd.status === "error" && <div className="h-14 rounded-sm border-b bg-card" />}
      {crowd.status === "ready" && (
        <div className="relative h-14 rounded-sm border-b bg-card">
          <input
            type="range"
            aria-label="Time"
            aria-valuetext={formatClock(atMinute(day, minute))}
            min={0}
            max={length}
            value={minute}
            onChange={(e) => onMove(Math.min(e.target.valueAsNumber, crowd.data.length - 1))}
            className="peer absolute inset-0 z-10 m-0 size-full cursor-ew-resize touch-none opacity-0 [&::-moz-range-thumb]:w-px [&::-webkit-slider-thumb]:w-px [&::-webkit-slider-thumb]:appearance-none"
          />
          <svg aria-hidden viewBox={`0 0 ${length} 1`} preserveAspectRatio="none" className="absolute inset-x-0 top-2 bottom-0 h-12 w-full">
            <path
              d={`M0 1 ${crowd.data.map((count, i) => `L${i} ${1 - count / peak}`).join(" ")} V1z`}
              vectorEffect="non-scaling-stroke"
              className="fill-primary/25 stroke-primary"
            />
          </svg>
          {tail > 0 && (
            <span aria-hidden className="pointer-events-none absolute inset-y-0 bg-highlight/20" style={{ left: share(Math.max(0, minute - tail)), width: share(Math.min(minute, tail)) }} />
          )}
          <span aria-hidden className="pointer-events-none absolute inset-y-0 w-0.5 -translate-x-1/2 bg-highlight" style={{ left: share(minute) }} />
          <span
            aria-hidden
            className="pointer-events-none absolute -top-2.5 -translate-x-1/2 rounded-full bg-highlight px-2 text-xs leading-5 font-semibold text-highlight-foreground tabular-nums peer-focus-visible:ring-2 peer-focus-visible:ring-ring"
            style={{ left: `clamp(1.5rem, ${share(minute)}, 100% - 1.5rem)` }}
          >
            {formatClock(atMinute(day, minute))}
          </span>
        </div>
      )}
      <div aria-hidden className="relative mt-1 h-4 text-xs text-muted-foreground tabular-nums">
        {hours.map((hour, i) => (
          <span
            key={i}
            className="absolute -translate-x-1/2 first:translate-x-0 last:-translate-x-full"
            style={{ left: share((hour.getTime() - day.getTime()) / 60_000) }}
          >
            {formatClock(hour)}
          </span>
        ))}
      </div>
    </section>
  );
}
