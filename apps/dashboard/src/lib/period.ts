import { create, PeriodSchema, timestampDate, timestampFromDate, type Period } from "@evd/sdk";

/** From when until when an event takes place, where the person at this computer is. */
export interface Dates {
  from: Date;
  to: Date;
}

const days = new Intl.DateTimeFormat("en-GB", { day: "numeric", month: "short", year: "numeric" });
const times = new Intl.DateTimeFormat("en-GB", {
  weekday: "short",
  day: "numeric",
  month: "short",
  year: "numeric",
  hour: "2-digit",
  minute: "2-digit",
});

export const datesOf = (period: Period | undefined): Dates | undefined =>
  period?.startsAt && period.endsAt && { from: timestampDate(period.startsAt), to: timestampDate(period.endsAt) };

export const toPeriod = ({ from, to }: Dates): Period =>
  create(PeriodSchema, { startsAt: timestampFromDate(from), endsAt: timestampFromDate(to) });

/** "12 – 13 Dec 2026" */
export const formatDays = ({ from, to }: Dates) => days.formatRange(from, to);

/** "Sat, 12 Dec 2026, 20:00 – Sun, 13 Dec 2026, 06:00" */
export const formatDates = ({ from, to }: Dates) => times.formatRange(from, to);

/** `clock` is "20:00". */
export function atClock(day: Date, clock: string): Date {
  const [hours, minutes] = clock.split(":").map(Number);
  return new Date(day.getFullYear(), day.getMonth(), day.getDate(), hours, minutes);
}
