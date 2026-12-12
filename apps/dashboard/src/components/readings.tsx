import { LiveRidge } from "@/components/live-ridge";
import { Stat, Stats } from "@/components/stats";
import { Skeleton } from "@/components/ui/skeleton";
import { useReadings } from "@/lib/events";

/** Shows whether the basestations are sending. */
export function ReadingsOfLastMinute() {
  const readings = useReadings();
  return (
    <div className="flex min-w-0 flex-1 items-end gap-6 border-l pl-6">
      {readings ? (
        <LiveRidge readings={readings} className="min-w-0 flex-1 self-stretch text-highlight" />
      ) : (
        <Skeleton className="min-w-0 flex-1 self-stretch" />
      )}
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
