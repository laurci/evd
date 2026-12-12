import { useState } from "react";
import { CalendarDays, ChevronLeft, ChevronRight } from "lucide-react";
import { Button } from "@/components/ui/button";
import { formatDay } from "@/lib/format";
import { dayAfter } from "@/lib/history";
import { cn } from "@/lib/utils";

const WEEKDAYS = ["Mo", "Tu", "We", "Th", "Fr", "Sa", "Su"];

const monthName = new Intl.DateTimeFormat("en-GB", { month: "long", year: "numeric" });
const fullDate = new Intl.DateTimeFormat("en-GB", { dateStyle: "full" });

const monthOf = (day: Date, offset = 0) => new Date(day.getFullYear(), day.getMonth() + offset);

function daysOf(month: Date): Date[] {
  const days = [];
  for (let day = month; day < monthOf(month, 1); day = dayAfter(day)) days.push(day);
  return days;
}

function Calendar({ days, day, onPick }: { days: Date[]; day: Date; onPick: (day: Date) => void }) {
  const [month, setMonth] = useState(monthOf(day));
  const known = new Map(days.map((day) => [day.getTime(), day]));
  return (
    <>
      <div className="mb-2 flex items-center justify-between">
        <Button variant="ghost" size="icon" aria-label="Previous month" disabled={days[0]! >= month} onClick={() => setMonth(monthOf(month, -1))}>
          <ChevronLeft aria-hidden />
        </Button>
        <p aria-live="polite" className="font-semibold">
          {monthName.format(month)}
        </p>
        <Button variant="ghost" size="icon" aria-label="Next month" disabled={days.at(-1)! < monthOf(month, 1)} onClick={() => setMonth(monthOf(month, 1))}>
          <ChevronRight aria-hidden />
        </Button>
      </div>
      <div className="grid grid-cols-7 gap-0.5 text-center">
        {WEEKDAYS.map((name) => (
          <span key={name} aria-hidden className="py-1 text-xs text-muted-foreground">
            {name}
          </span>
        ))}
        {daysOf(month).map((date, i) => {
          const recorded = known.get(date.getTime());
          const isPicked = date.getTime() === day.getTime();
          return (
            <button
              key={i}
              type="button"
              disabled={!recorded}
              title={recorded ? undefined : "Nothing recorded"}
              aria-label={fullDate.format(date)}
              aria-pressed={isPicked}
              style={i === 0 ? { gridColumnStart: ((date.getDay() + 6) % 7) + 1 } : undefined}
              className={cn(
                "size-9 rounded-md font-medium tabular-nums outline-none transition-colors hover:bg-accent focus-visible:ring-2 focus-visible:ring-ring disabled:bg-transparent disabled:font-normal disabled:text-muted-foreground/50",
                isPicked && "bg-primary text-primary-foreground hover:bg-primary",
              )}
              onClick={(e) => {
                e.currentTarget.closest<HTMLElement>("[popover]")?.hidePopover();
                if (recorded) onPick(recorded);
              }}
            >
              {date.getDate()}
            </button>
          );
        })}
      </div>
    </>
  );
}

/** Picks one of `days`, which has at least one and is sorted, oldest first. */
export function DayPicker({ days, day, onPick }: { days: Date[]; day: Date; onPick: (day: Date) => void }) {
  const index = days.indexOf(day);
  const [before, after] = [days[index - 1], days[index + 1]];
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
        <Calendar key={day.getTime()} days={days} day={day} onPick={onPick} />
      </div>
    </div>
  );
}
