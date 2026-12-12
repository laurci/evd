import { useState } from "react";
import { Stat, Stats } from "@/components/stats";
import { Skeleton } from "@/components/ui/skeleton";
import { useReadings, type Readings } from "@/lib/events";
import { cn } from "@/lib/utils";

const REFRESH_SECONDS = 10;
const BAR_SECONDS = 2;
/** Readings in a bar that fill at least this much of the height, so one bracelet doesn't look like a crowd. */
const LOWEST_PEAK = 8;

function toBars({ second, perSecond }: Readings) {
  const first = second - perSecond.length + 1;
  return Array.from({ length: perSecond.length / BAR_SECONDS }, (_, i) => {
    const start = i * BAR_SECONDS;
    return {
      key: Math.floor((first + start) / BAR_SECONDS),
      readings: perSecond.slice(start, start + BAR_SECONDS).reduce((sum, n) => sum + n, 0),
    };
  });
}

/** The newest on the right: the more readings came in, the higher the bar. */
function Bars({ latest }: { latest: Readings }) {
  const [drawn, setDrawn] = useState(latest);
  if (latest.second - drawn.second >= REFRESH_SECONDS) setDrawn(latest);

  const bars = toBars(drawn);
  const peak = Math.max(LOWEST_PEAK, ...bars.map(({ readings }) => readings));
  return (
    <div role="img" aria-label="Readings over the last minute" className="flex min-w-0 flex-1 items-end gap-1 self-stretch text-highlight">
      {bars.map(({ key, readings }) => (
        <div
          key={key}
          style={{ height: `${(readings / peak) * 100}%` }}
          className={cn(
            "min-h-0.5 flex-1 rounded-t-sm bg-current transition-[height] duration-500 ease-(--ease-out-soft) starting:h-0!",
            readings === 0 && "opacity-30",
          )}
        />
      ))}
    </div>
  );
}

/** Shows whether the basestations are sending. */
export function ReadingsOfLastMinute() {
  const readings = useReadings();
  return (
    <div className="flex min-w-0 flex-1 items-end gap-6 border-l pl-6">
      {readings ? <Bars latest={readings} /> : <Skeleton className="min-w-0 flex-1 self-stretch" />}
      <Stats className="mb-0 grid-cols-1 border-l pl-6">
        <Stat
          label="Readings"
          value={readings?.perSecond.reduce((sum, n) => sum + n, 0).toLocaleString("en")}
          hint="in the last minute"
        />
      </Stats>
    </div>
  );
}
