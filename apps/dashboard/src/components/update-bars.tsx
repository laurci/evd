import { useEffect, useRef, useState } from "react";
import { useLiveEvents } from "@/lib/events";
import { cn } from "@/lib/utils";

const REFRESH_MS = 10_000;
const BAR_MS = 2_000;
const BARS = 60_000 / BAR_MS;
/** Updates in a bar that fill at least this much of the height, so a quiet minute doesn't look like a storm. */
const LOWEST_PEAK = 4;

interface Bar {
  /** Since 1970, in steps of `BAR_MS`. */
  step: number;
  updates: number;
}

function lastMinute(arrivals: number[]): Bar[] {
  const first = Math.floor(Date.now() / BAR_MS) - BARS;
  const bars = Array.from({ length: BARS }, (_, i) => ({ step: first + i, updates: 0 }));
  for (const at of arrivals) {
    const bar = bars[Math.floor(at / BAR_MS) - first];
    if (bar) bar.updates++;
  }
  return bars;
}

/** The last minute, the newest on the right: the more updates came in, the higher the bar. In the text color. */
export function UpdateBars({ className }: { className?: string }) {
  const { arrivals } = useLiveEvents();
  const latest = useRef(arrivals);
  const [bars, setBars] = useState(() => lastMinute(arrivals));

  useEffect(() => {
    latest.current = arrivals;
  }, [arrivals]);

  useEffect(() => {
    const id = setInterval(() => setBars(lastMinute(latest.current)), REFRESH_MS);
    return () => clearInterval(id);
  }, []);

  const peak = Math.max(LOWEST_PEAK, ...bars.map(({ updates }) => updates));
  return (
    <div role="img" aria-label="Updates over the last minute" className={cn("flex items-end gap-1", className)}>
      {bars.map(({ step, updates }) => (
        <div
          key={step}
          style={{ height: `${(updates / peak) * 100}%` }}
          className={cn(
            "min-h-0.5 flex-1 rounded-t-sm bg-current transition-[height] duration-500 ease-(--ease-out-soft) starting:h-0!",
            updates === 0 && "opacity-30",
          )}
        />
      ))}
    </div>
  );
}
