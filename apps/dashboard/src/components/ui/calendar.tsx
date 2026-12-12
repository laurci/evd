import { useState, type ComponentProps } from "react";
import { ChevronLeft, ChevronRight } from "lucide-react";
import { Button } from "@/components/ui/button";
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

/** A month at a time, from the one of `start`. It can't go further than the months of `first` and `last`. */
export function Calendar({ start, first, last, dayProps }: {
  start: Date;
  first?: Date;
  last?: Date;
  dayProps: (day: Date) => ComponentProps<"button">;
}) {
  const [month, setMonth] = useState(monthOf(start));
  return (
    <>
      <div className="mb-2 flex items-center justify-between">
        <Button type="button" variant="ghost" size="icon" aria-label="Previous month" disabled={first && first >= month} onClick={() => setMonth(monthOf(month, -1))}>
          <ChevronLeft aria-hidden />
        </Button>
        <p aria-live="polite" className="font-semibold">
          {monthName.format(month)}
        </p>
        <Button type="button" variant="ghost" size="icon" aria-label="Next month" disabled={last && last < monthOf(month, 1)} onClick={() => setMonth(monthOf(month, 1))}>
          <ChevronRight aria-hidden />
        </Button>
      </div>
      <div className="grid grid-cols-7 gap-0.5 text-center">
        {WEEKDAYS.map((name) => (
          <span key={name} aria-hidden className="py-1 text-xs text-muted-foreground">
            {name}
          </span>
        ))}
        {daysOf(month).map((day, i) => {
          const { className, ...props } = dayProps(day);
          return (
            <button
              key={i}
              type="button"
              aria-label={fullDate.format(day)}
              style={i === 0 ? { gridColumnStart: ((day.getDay() + 6) % 7) + 1 } : undefined}
              className={cn(
                "size-9 rounded-md font-medium tabular-nums outline-none transition-colors hover:bg-accent focus-visible:ring-2 focus-visible:ring-ring disabled:bg-transparent disabled:font-normal disabled:text-muted-foreground/50 aria-pressed:bg-primary aria-pressed:text-primary-foreground aria-pressed:hover:bg-primary",
                className,
              )}
              {...props}
            >
              {day.getDate()}
            </button>
          );
        })}
      </div>
    </>
  );
}
