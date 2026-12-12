import { CalendarDays, ChevronLeft, ChevronRight } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Calendar } from "@/components/ui/calendar";
import { formatDay } from "@/lib/format";

/** Picks one of `days`, which has at least one and is sorted, oldest first. */
export function DayPicker({ days, day, onPick }: { days: Date[]; day: Date; onPick: (day: Date) => void }) {
  const index = days.indexOf(day);
  const [before, after] = [days[index - 1], days[index + 1]];
  const known = new Map(days.map((day) => [day.getTime(), day]));
  return (
    <div className="flex rounded-md border [anchor-name:--day-picker]">
      <Button variant="ghost" size="icon" aria-label="Previous day with data" title="Previous day with data" disabled={!before} onClick={() => before && onPick(before)}>
        <ChevronLeft aria-hidden />
      </Button>
      <Button variant="ghost" className="min-w-36 tabular-nums" popoverTarget="days">
        <CalendarDays aria-hidden /> {formatDay(day)}
      </Button>
      <Button variant="ghost" size="icon" aria-label="Next day with data" title="Next day with data" disabled={!after} onClick={() => after && onPick(after)}>
        <ChevronRight aria-hidden />
      </Button>
      <div
        id="days"
        popover="auto"
        role="dialog"
        aria-label="Pick a day"
        className="inset-auto m-0 mt-1.5 origin-top-right rounded-lg border bg-popover p-3 text-sm text-popover-foreground shadow-lg [position-anchor:--day-picker] [position-area:bottom_span-left] animate-in fade-in zoom-in-95 duration-150"
      >
        <Calendar
          key={day.getTime()}
          start={day}
          first={days[0]}
          last={days.at(-1)}
          dayProps={(date) => {
            const recorded = known.get(date.getTime());
            return {
              disabled: !recorded,
              title: recorded ? undefined : "Nothing recorded",
              "aria-pressed": date.getTime() === day.getTime(),
              onClick: (e) => {
                e.currentTarget.closest<HTMLElement>("[popover]")?.hidePopover();
                if (recorded) onPick(recorded);
              },
            };
          }}
        />
      </div>
    </div>
  );
}
