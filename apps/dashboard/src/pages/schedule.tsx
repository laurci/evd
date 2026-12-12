import { useState, type ReactNode } from "react";
import { CalendarDays, Music, Plus, TriangleAlert, Upload } from "lucide-react";
import { Link } from "react-router";
import { Subject } from "@evd/sdk";
import { ActDialog, type Draft } from "@/components/act-dialog";
import { EmptyState } from "@/components/empty-state";
import { ImportSchedule } from "@/components/import-schedule";
import { PageHeader } from "@/components/layout";
import { ScheduleTimeline } from "@/components/schedule-timeline";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";
import { Loading, Skeleton } from "@/components/ui/skeleton";
import { useFestivals } from "@/lib/festivals";
import { formatDay } from "@/lib/format";
import { atClock, datesOf } from "@/lib/period";
import { loadPlaces } from "@/lib/places";
import { festivalDay, festivalDays, loadSchedule, stagesOf, type Act } from "@/lib/schedule";
import { useApi, useReloadable } from "@/lib/use-api";
import { cn } from "@/lib/utils";

function Header({ children }: { children?: ReactNode }) {
  return (
    <PageHeader title="Schedule" description="Who plays when, on which stage. People pick artists in the app, and their bracelet reminds them before the start.">
      {children}
    </PageHeader>
  );
}

const isSameDay = (a: Date, b: Date) => a.getTime() === b.getTime();

/** Today, if it's one of them. */
const dayToOpen = (days: Date[]) => days.find((day) => isSameDay(day, festivalDay(new Date()))) ?? days[0];

export function Schedule() {
  const { current } = useFestivals();
  const { state: schedule, reload } = useReloadable(loadSchedule, { subject: Subject.SCHEDULE });
  const places = useApi(loadPlaces, Subject.PLACES);
  const [picked, setPicked] = useState<Date>();
  const [open, setOpen] = useState<{ dialog: "import" } | { dialog: "act"; draft: Draft }>();

  if (schedule.status === "error" || places.status === "error") {
    return (
      <>
        <Header />
        <Card>
          <EmptyState icon={TriangleAlert} title="Couldn't load the schedule" description="The API didn't answer. This page tries again every 30 seconds." />
        </Card>
      </>
    );
  }
  if (schedule.status === "loading" || places.status === "loading") {
    return (
      <>
        <Header />
        <Loading>
          <Skeleton className="h-96 rounded-xl" />
        </Loading>
      </>
    );
  }

  const acts = schedule.data;
  const stages = stagesOf(places.data);
  const dates = datesOf(current.period);
  const days = festivalDays(dates, acts);
  const day = days.find((day) => picked && isSameDay(day, picked)) ?? dayToOpen(days);

  if (!day) {
    return (
      <>
        <Header />
        <Card>
          <EmptyState icon={CalendarDays} title="When is the event?" description="The schedule goes over its days, so set the dates first.">
            <Button asChild className="mt-2">
              <Link to="/settings#general">Set the dates</Link>
            </Button>
          </EmptyState>
        </Card>
      </>
    );
  }
  if (stages.length === 0 && acts.length === 0) {
    return (
      <>
        <Header />
        <Card>
          <EmptyState icon={Music} title="No stages yet" description="Every artist plays on one of the stages on the event's map, so put a stage on it first.">
            <Button asChild className="mt-2">
              <Link to="/settings#map">Add a stage</Link>
            </Button>
          </EmptyState>
        </Card>
      </>
    );
  }

  const add = (from: Date, stageId?: number) => setOpen({ dialog: "act", draft: { from, stageId } });
  const ofDay = (day: Date, all: Act[]) => all.filter(({ from }) => isSameDay(festivalDay(from), day));
  const today = ofDay(day, acts);
  const names = new Map(places.data.map(({ id, name }) => [id, name]));
  const rowIds = new Set<number | undefined>([...stages.map(({ id }) => id), ...today.map(({ stageId }) => stageId)]);
  const rows = [...rowIds].map((stageId) => ({ stageId, name: (stageId && names.get(stageId)) || "Without a stage" }));
  const close = () => {
    setOpen(undefined);
    void reload();
  };

  return (
    <>
      <Header>
        <div className="flex gap-2">
          <Button variant="outline" disabled={stages.length === 0} onClick={() => setOpen({ dialog: "import" })}>
            <Upload aria-hidden /> Import a file
          </Button>
          <Button
            disabled={stages.length === 0}
            onClick={() => add(dates && isSameDay(festivalDay(dates.from), day) && dates.from > atClock(day, "20:00") ? dates.from : atClock(day, "20:00"))}
          >
            <Plus aria-hidden /> Add an artist
          </Button>
        </div>
      </Header>
      <Card className="gap-5 pt-4">
        <div role="group" aria-label="Day" className="flex flex-wrap gap-1 px-5">
          {days.map((each) => (
            <Button
              key={each.getTime()}
              variant="ghost"
              aria-pressed={isSameDay(each, day)}
              className={cn("text-muted-foreground tabular-nums", isSameDay(each, day) && "bg-accent text-foreground")}
              onClick={() => setPicked(each)}
            >
              {formatDay(each)}
              <span className="text-xs font-normal text-muted-foreground">{ofDay(each, acts).length}</span>
            </Button>
          ))}
        </div>
        <ScheduleTimeline
          key={day.getTime()}
          day={day}
          dates={dates}
          acts={today}
          rows={rows}
          onAdd={(stageId, from) => add(from, stageId)}
          onPick={(draft) => setOpen({ dialog: "act", draft })}
        />
        {acts.length === 0 && (
          <p className="px-5 text-sm text-muted-foreground">Nobody is on the schedule yet. Click on a stage's row to add an artist at that time, or import a file.</p>
        )}
      </Card>
      {open?.dialog === "act" && <ActDialog draft={open.draft} acts={acts} stages={stages} onClose={close} />}
      {open?.dialog === "import" && <ImportSchedule acts={acts} stages={stages} onClose={close} />}
    </>
  );
}
