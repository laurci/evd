import { useRef, useState } from "react";
import { Images, TriangleAlert } from "lucide-react";
import { Link } from "react-router";
import { Subject } from "@evd/sdk";
import { EmptyState } from "@/components/empty-state";
import { PageHeader } from "@/components/layout";
import { MediaPanel, type Upload } from "@/components/media-panel";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";
import { Loading, Skeleton } from "@/components/ui/skeleton";
import { formatClock, formatDay } from "@/lib/format";
import { loadMedia, uploadMedia, whyNot } from "@/lib/media";
import { loadPlaces } from "@/lib/places";
import { festivalDay, festivalDays, loadSchedule, type Act } from "@/lib/schedule";
import { useApi, useReloadable } from "@/lib/use-api";
import { cn } from "@/lib/utils";

const header = <PageHeader title="Media" description="Photos and videos of shows. The app mixes them into the stories of everyone who was there, the next morning at 09:00." />;

/** One after the other, so that a hundred files don't fill the memory. They go on when another show is picked. */
function useUploads(onDone: () => void) {
  const [uploads, setUploads] = useState<Upload[]>([]);
  const last = useRef(Promise.resolve());
  const count = useRef(0);

  const remove = (id: number) => setUploads((all) => all.filter((upload) => upload.id !== id));
  const add = (actId: number, file: File) => {
    const id = ++count.current;
    setUploads((all) => [...all, { id, actId, name: file.name }]);
    last.current = last.current
      .then(() => uploadMedia(actId, file))
      .then(
        () => {
          remove(id);
          onDone();
        },
        (error: unknown) => setUploads((all) => all.map((upload) => (upload.id === id ? { ...upload, problem: whyNot(error) } : upload))),
      );
  };
  return { uploads, add, remove };
}

/** The last show that has started, because that's the one people have files of. */
const actToOpen = (acts: Act[]) => acts.filter(({ from }) => from <= new Date()).at(-1) ?? acts[0];

const showInList = (button: HTMLButtonElement | null) => button?.scrollIntoView({ block: "nearest" });

export function Media() {
  const schedule = useApi(loadSchedule, Subject.SCHEDULE);
  const places = useApi(loadPlaces, Subject.PLACES);
  const { state: media, reload } = useReloadable(loadMedia, { subject: Subject.MEDIA });
  const { uploads, add, remove } = useUploads(() => void reload());
  const [picked, setPicked] = useState<number>();

  if (schedule.status === "error" || places.status === "error" || media.status === "error") {
    return (
      <>
        {header}
        <Card>
          <EmptyState icon={TriangleAlert} title="Couldn't load the media" description="The API didn't answer. This page tries again every 30 seconds." />
        </Card>
      </>
    );
  }
  if (schedule.status === "loading" || places.status === "loading" || media.status === "loading") {
    return (
      <>
        {header}
        <Loading className="grid grid-cols-[20rem_1fr] gap-6">
          <Skeleton className="h-96 rounded-xl" />
          <Skeleton className="h-96 rounded-xl" />
        </Loading>
      </>
    );
  }

  const acts = schedule.data;
  const act = acts.find(({ id }) => id === picked) ?? actToOpen(acts);
  if (!act) {
    return (
      <>
        {header}
        <Card>
          <EmptyState icon={Images} title="No shows yet" description="Photos and videos belong to a show, so put the artists on the schedule first.">
            <Button asChild className="mt-2">
              <Link to="/schedule">Open the schedule</Link>
            </Button>
          </EmptyState>
        </Card>
      </>
    );
  }

  const names = new Map(places.data.map(({ id, name }) => [id, name]));
  const stageOf = ({ stageId }: Act) => (stageId && names.get(stageId)) || "Without a stage";
  const days = festivalDays(undefined, acts).map((day) => ({ day, ofDay: acts.filter(({ from }) => festivalDay(from).getTime() === day.getTime()) }));
  const countOf = (id: number) => media.data.filter(({ performanceId }) => performanceId === id).length;

  return (
    <>
      {header}
      <div className="grid min-h-96 flex-1 grid-cols-[20rem_1fr] grid-rows-[minmax(0,1fr)] items-start gap-6">
        <Card className="max-h-full gap-0 overflow-y-auto py-0">
          <nav aria-label="Shows" className="pb-2">
            {days.map(({ day, ofDay }) => (
              <section key={day.getTime()} aria-label={formatDay(day)}>
                <h2 className="sticky top-0 z-1 bg-card px-5 pt-4 pb-1.5 text-xs font-medium text-muted-foreground">{formatDay(day)}</h2>
                <ul className="px-2">
                  {ofDay.map((each) => (
                    <li key={each.id}>
                      <button
                        ref={each.id === act.id ? showInList : undefined}
                        type="button"
                        aria-current={each.id === act.id}
                        className={cn(
                          "flex w-full scroll-mt-12 items-center gap-3 rounded-md px-3 py-2 text-left text-sm outline-none transition-colors hover:bg-accent focus-visible:ring-2 focus-visible:ring-ring",
                          each.id === act.id && "bg-accent",
                        )}
                        onClick={() => setPicked(each.id)}
                      >
                        <span className="min-w-0 flex-1">
                          <span className="block truncate font-medium">{each.artist}</span>
                          <span className="block truncate text-xs text-muted-foreground tabular-nums">
                            {formatClock(each.from)} · {stageOf(each)}
                          </span>
                        </span>
                        <span className={cn("text-xs tabular-nums", countOf(each.id) === 0 && "text-muted-foreground")}>{countOf(each.id)}</span>
                      </button>
                    </li>
                  ))}
                </ul>
              </section>
            ))}
          </nav>
        </Card>
        <MediaPanel
          key={act.id}
          act={act}
          stage={stageOf(act)}
          items={media.data.filter(({ performanceId }) => performanceId === act.id)}
          uploads={uploads.filter(({ actId }) => actId === act.id)}
          onFile={(file) => add(act.id, file)}
          onDismiss={remove}
          onChange={() => void reload()}
        />
      </div>
    </>
  );
}
