import { useId, useState } from "react";
import { CalendarDays } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Calendar } from "@/components/ui/calendar";
import { Input } from "@/components/ui/input";
import { formatClock, formatDay } from "@/lib/format";
import { startOfDay } from "@/lib/history";
import { atClock, formatDates, type Dates } from "@/lib/period";
import { cn } from "@/lib/utils";

const USUAL = { from: "10:00", to: "23:00" };

const TIME_ZONE = Intl.DateTimeFormat().resolvedOptions().timeZone;

function Time({ label, at, onChange }: { label: string; at: Date | undefined; onChange: (at: Date) => void }) {
  return (
    <label className="flex flex-col gap-1.5">
      <span>
        {label} <span className="text-muted-foreground">{at && formatDay(at)}</span>
      </span>
      <Input
        type="time"
        required
        disabled={!at}
        className="tabular-nums disabled:opacity-50"
        value={at ? formatClock(at) : ""}
        onChange={(e) => at && e.target.value && onChange(atClock(at, e.target.value))}
        onKeyDown={(e) => {
          if (e.key !== "Enter") return;
          e.preventDefault();
          e.currentTarget.closest<HTMLElement>("[popover]")?.hidePopover();
        }}
      />
    </label>
  );
}

/** Opens a calendar to click the first and the last day in, with the times below it. */
export function DatesPicker({ value, onChange }: { value: Dates | undefined; onChange: (value: Dates | undefined) => void }) {
  const id = useId();
  const [firstDay, setFirstDay] = useState<Date>();

  function pick(day: Date) {
    const [from, to] = firstDay && firstDay > day ? [day, firstDay] : [firstDay ?? day, day];
    onChange({
      from: atClock(from, value ? formatClock(value.from) : USUAL.from),
      to: atClock(to, value ? formatClock(value.to) : USUAL.to),
    });
    setFirstDay(firstDay ? undefined : day);
  }

  const days = value && { from: startOfDay(value.from), to: startOfDay(value.to) };

  return (
    <div className="flex flex-col gap-1.5 text-sm">
      <span id={`${id}-label`}>Dates</span>
      <button
        type="button"
        id={`${id}-button`}
        popoverTarget={`${id}-panel`}
        aria-labelledby={`${id}-label ${id}-button`}
        aria-describedby={`${id}-hint`}
        className="flex h-9 items-center gap-2.5 rounded-md border border-input px-3 text-left tabular-nums outline-none hover:bg-accent focus-visible:ring-2 focus-visible:ring-ring"
      >
        <CalendarDays aria-hidden className="size-4 shrink-0 text-muted-foreground" />
        {value ? formatDates(value) : <span className="text-muted-foreground">Not decided yet</span>}
      </button>
      <span id={`${id}-hint`} className="text-xs text-muted-foreground">
        When it starts and ends, in your time zone ({TIME_ZONE}).
      </span>
      <div
        id={`${id}-panel`}
        popover="auto"
        role="dialog"
        aria-label="Pick the dates"
        className="inset-auto m-0 my-1.5 rounded-lg border bg-popover p-3 text-popover-foreground shadow-lg [position-area:bottom_span-right] [position-try-fallbacks:flip-block,right_span-bottom,right_span-top]"
        onToggle={(e) => e.newState === "closed" && setFirstDay(undefined)}
      >
        <Calendar
          start={value?.from ?? new Date()}
          dayProps={(day) => ({
            "aria-pressed": day.getTime() === days?.from.getTime() || day.getTime() === days?.to.getTime(),
            className: cn(days && days.from < day && day < days.to && "bg-primary/20"),
            onClick: () => pick(day),
          })}
        />
        <div className="mt-3 grid grid-cols-2 gap-3 border-t pt-3">
          <Time label="Starts" at={value?.from} onChange={(from) => value && onChange({ ...value, from })} />
          <Time label="Ends" at={value?.to} onChange={(to) => value && onChange({ ...value, to })} />
        </div>
        <div className="mt-3 flex items-center gap-2">
          <p role="status" className="mr-auto text-xs text-muted-foreground">
            {firstDay ? "Now click the last day" : !value && "Click the first day"}
          </p>
          {value && (
            <Button
              type="button"
              variant="ghost"
              size="sm"
              onClick={() => {
                setFirstDay(undefined);
                onChange(undefined);
              }}
            >
              Clear
            </Button>
          )}
          <Button type="button" size="sm" popoverTarget={`${id}-panel`} popoverTargetAction="hide">
            Done
          </Button>
        </div>
      </div>
    </div>
  );
}
