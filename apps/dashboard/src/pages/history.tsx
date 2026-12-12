import { useCallback, useState, type ReactNode } from "react";
import { ChevronLeft, TriangleAlert } from "lucide-react";
import { Link } from "react-router";
import type { EvdClient } from "@evd/sdk";
import { CrowdMap, CrowdMapSkeleton, useMapChoice, type MapChoice } from "@/components/crowd-map";
import { DayPicker } from "@/components/day-picker";
import { matches } from "@/components/demographic-filters";
import { EmptyState } from "@/components/empty-state";
import { Timeline } from "@/components/timeline";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";
import { toSegment, type Segment } from "@/lib/audience";
import { useFestivals } from "@/lib/festivals";
import { formatClock } from "@/lib/format";
import { atMinute, busiestMinute, crowdByMinute, loadDay, loadDays, startOfDay, trailsBetween, whereAt } from "@/lib/history";
import { loadPlaces } from "@/lib/places";
import { mapLoaded, useApi, useReloadable } from "@/lib/use-api";

const AROUND = "20.75rem";

/** At a single minute hardly anyone walks, so the flow map adds up the trips of the hour before it. */
const FLOW_MINUTES = 60;

function Header({ choice, children }: { choice: MapChoice; children?: ReactNode }) {
  return (
    <header className="mb-5 flex h-9 items-center gap-1">
      <Button asChild variant="ghost" size="icon" className="-ml-2.5">
        <Link to="/" state={choice} aria-label="Back to the Overview" title="Back to the Overview">
          <ChevronLeft aria-hidden className="size-5!" />
        </Link>
      </Button>
      <h1 className="mr-auto text-3xl font-extrabold tracking-tight [font-stretch:125%]">History</h1>
      {children}
    </header>
  );
}

function Days({ days, choice, onChoose }: { days: Date[]; choice: MapChoice; onChoose: (choice: MapChoice) => void }) {
  const { current } = useFestivals();
  const [day, setDay] = useState(days.at(-1)!);
  const [picked, setPicked] = useState<number>();
  const past = useReloadable(useCallback((crowd: EvdClient) => loadDay(crowd, day), [day]), "until-loaded").state;
  const places = mapLoaded(useApi(loadPlaces), (all) =>
    all.filter((place) => place.festivalId === current.id).map((place) => ({ ...place, online: true })),
  );

  const onMap = new Set(places.status === "ready" ? places.data.map(({ id }) => id) : []);
  const heard = mapLoaded(past, ({ people }) => people.filter(({ stays }) => stays.some(({ placeId }) => onMap.has(placeId))));
  const year = new Date().getFullYear();
  const crowdOf = (isShown: (segment: Segment) => boolean) =>
    mapLoaded(past, ({ people, minutes }) =>
      crowdByMinute(people.filter(({ bracelet }) => isShown(toSegment(bracelet.demographics, 1, year))), onMap, day, minutes),
    );
  const everyone = crowdOf(() => true);
  const minute = everyone.status === "ready" ? Math.min(picked ?? busiestMinute(everyone.data), everyone.data.length - 1) : 0;
  const tail = choice.view === "flow" ? FLOW_MINUTES : 0;
  const [from, at] = [atMinute(day, Math.max(0, minute - FLOW_MINUTES)), atMinute(day, minute)];

  return (
    <>
      <Header choice={choice}>
        <DayPicker days={days} day={day} onPick={setDay} />
      </Header>
      <CrowdMap
        choice={choice}
        onChoose={onChoose}
        bracelets={mapLoaded(heard, (people) => whereAt(people, at))}
        trails={mapLoaded(heard, (people) => trailsBetween(people, from, at))}
        places={places}
        wording={{
          near: (near, all) => `${near} of ${all} bracelets heard this day were near a place at ${formatClock(at)}.`,
          trips: `between ${formatClock(from)} and ${formatClock(at)}`,
          nobody: "No basestation of this event heard a bracelet this day.",
        }}
        around={AROUND}
        above={<Timeline day={day} crowd={crowdOf((segment) => matches(choice.filter, segment))} minute={minute} tail={tail} onMove={setPicked} />}
      />
    </>
  );
}

/** The map of the Overview, at any minute that basestations heard someone. */
export function History() {
  const { id } = useFestivals().current;
  const [choice, setChoice] = useMapChoice();
  const days = useReloadable(useCallback((crowd: EvdClient) => loadDays(crowd, id), [id]), "until-loaded").state;

  switch (days.status) {
    case "loading":
      return (
        <>
          <Header choice={choice} />
          <CrowdMapSkeleton
            around={AROUND}
            above={<Timeline day={startOfDay(new Date())} crowd={{ status: "loading" }} minute={0} tail={0} onMove={() => {}} />}
          />
        </>
      );
    case "error":
      return (
        <>
          <Header choice={choice} />
          <Card>
            <EmptyState icon={TriangleAlert} title="Couldn't load the history" description="The API didn't answer. This page tries again every 30 seconds." />
          </Card>
        </>
      );
    case "ready":
      return <Days days={days.data.length > 0 ? days.data : [startOfDay(new Date())]} choice={choice} onChoose={setChoice} />;
  }
}
