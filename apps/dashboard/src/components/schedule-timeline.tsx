import { useEffect, useState, type MouseEvent } from "react";
import { Heart } from "lucide-react";
import { formatClock } from "@/lib/format";
import { dayAfter } from "@/lib/history";
import type { Dates } from "@/lib/period";
import { festivalDay, type Act } from "@/lib/schedule";
import { cn } from "@/lib/utils";

const HOUR = 60 * 60_000;
const NEW_ACTS_EVERY = HOUR / 2;

function useNow(everyMs: number): Date {
  const [now, setNow] = useState(() => new Date());
  useEffect(() => {
    const id = setInterval(() => setNow(new Date()), everyMs);
    return () => clearInterval(id);
  }, [everyMs]);
  return now;
}

const hourOf = (at: Date, offset = 0) => new Date(at.getFullYear(), at.getMonth(), at.getDate(), at.getHours() + offset);

/** The hours to show of a day: from noon to midnight while the event is on, and whenever else someone plays. */
function hoursOf(day: Date, dates: Dates | undefined, acts: Act[]): Dates {
  const isFirst = dates && festivalDay(dates.from).getTime() === day.getTime();
  const isLast = dates && festivalDay(new Date(dates.to.getTime() - 1)).getTime() === day.getTime();
  const from = Math.min(isFirst ? dates.from.getTime() : day.getTime() + 12 * HOUR, ...acts.map(({ from }) => from.getTime()));
  const to = Math.max(isLast ? dates.to.getTime() : dayAfter(day).getTime(), ...acts.map(({ to }) => to.getTime()));
  return { from: hourOf(new Date(from)), to: hourOf(new Date(to - 1), 1) };
}

interface Row {
  /** Undefined for the artists whose stage was deleted. */
  stageId: number | undefined;
  name: string;
}

/** One day of the schedule: a row for each stage, with everyone who plays on it. */
export function ScheduleTimeline({ day, dates, acts, rows, onAdd, onPick }: {
  day: Date;
  dates: Dates | undefined;
  /** Only those of this day. */
  acts: Act[];
  rows: Row[];
  onAdd: (stageId: number, from: Date) => void;
  onPick: (act: Act) => void;
}) {
  const now = useNow(30_000);
  const { from, to } = hoursOf(day, dates, acts);
  const length = to.getTime() - from.getTime();
  const hours = Array.from({ length: Math.round(length / HOUR) }, (_, i) => new Date(from.getTime() + i * HOUR));
  const share = (at: Date) => `${((at.getTime() - from.getTime()) / length) * 100}%`;
  const isToday = from <= now && now < to;

  function add(event: MouseEvent<HTMLElement>, stageId: number) {
    if (event.target !== event.currentTarget) return;
    const { left, width } = event.currentTarget.getBoundingClientRect();
    const clicked = from.getTime() + ((event.clientX - left) / width) * length;
    onAdd(stageId, new Date(Math.floor(clicked / NEW_ACTS_EVERY) * NEW_ACTS_EVERY));
  }

  return (
    <div className="overflow-x-auto px-5 pb-2">
      <div className="grid grid-cols-[9rem_minmax(0,1fr)]" style={{ minWidth: `${9 + hours.length * 4.5}rem` }}>
        <span />
        <div aria-hidden className="relative mt-0.5 h-7 text-xs text-muted-foreground tabular-nums">
          {hours
            .filter((hour) => !isToday || now.getTime() - hour.getTime() < -HOUR / 3 || now.getTime() - hour.getTime() > (HOUR * 2) / 3)
            .map((hour) => (
              <span key={hour.getTime()} className="absolute" style={{ left: share(hour) }}>
                {formatClock(hour)}
              </span>
            ))}
          {isToday && (
            <span className="absolute -top-0.5 z-10 -translate-x-1/2 rounded-full bg-highlight px-2 text-xs leading-5 font-semibold text-highlight-foreground" style={{ left: share(now) }}>
              {formatClock(now)}
            </span>
          )}
        </div>
        {rows.map(({ stageId, name }) => (
          <section key={stageId ?? 0} aria-label={name} className="contents">
            <h3 className={cn("flex items-center border-t pr-4 text-sm font-medium wrap-anywhere", stageId === undefined && "text-destructive")}>{name}</h3>
            <div
              title={stageId === undefined ? undefined : "Click to add an artist here"}
              className={cn("relative h-18 border-t bg-[linear-gradient(to_right,var(--border)_1px,transparent_1px)]", stageId !== undefined && "cursor-copy")}
              style={{ backgroundSize: `${100 / hours.length}% 100%` }}
              onClick={(e) => stageId !== undefined && add(e, stageId)}
            >
              {isToday && <span aria-hidden className="pointer-events-none absolute inset-y-0 w-0.5 -translate-x-1/2 bg-highlight" style={{ left: share(now) }} />}
              {acts
                .filter((act) => act.stageId === stageId)
                .map((act) => {
                  const isOn = act.from <= now && now < act.to;
                  const times = `${formatClock(act.from)}–${formatClock(act.to)}`;
                  return (
                    <button
                      key={act.id}
                      type="button"
                      title={`${act.artist}, ${times}`}
                      aria-label={`${act.artist}, ${times}${isOn ? ", on now" : ""}${act.interested > 0 ? `, ${act.interested} interested` : ""}`}
                      className={cn(
                        "absolute inset-y-1.5 flex cursor-pointer flex-col justify-center gap-0.5 overflow-hidden rounded-md border-l-3 bg-[color-mix(in_oklab,var(--primary)_22%,var(--card))] px-2 text-left outline-none transition-colors hover:bg-[color-mix(in_oklab,var(--primary)_34%,var(--card))] focus-visible:ring-2 focus-visible:ring-ring",
                        isOn ? "border-highlight" : "border-primary",
                        act.to <= now && "opacity-60",
                      )}
                      style={{ left: `calc(${share(act.from)} + 1px)`, width: `calc(${((act.to.getTime() - act.from.getTime()) / length) * 100}% - 2px)` }}
                      onClick={() => onPick(act)}
                    >
                      <span className="truncate text-sm leading-5 font-semibold">{act.artist}</span>
                      <span className="flex items-center gap-2 truncate text-xs text-muted-foreground tabular-nums">
                        {times}
                        {act.interested > 0 && (
                          <span className="flex items-center gap-1">
                            <Heart aria-hidden className="size-3 fill-current" />
                            {act.interested.toLocaleString("en")}
                          </span>
                        )}
                      </span>
                    </button>
                  );
                })}
            </div>
          </section>
        ))}
      </div>
    </div>
  );
}
