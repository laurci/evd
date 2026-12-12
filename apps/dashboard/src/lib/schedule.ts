import { PlaceKind, type Performance, type Place } from "@evd/sdk";
import { api, type Crowd } from "@/lib/api";
import { formatClock } from "@/lib/format";
import { dayAfter, startOfDay } from "@/lib/history";
import { datesOf, formatDates, toPeriod, type Dates } from "@/lib/period";

/** Someone who plays on a stage, once. */
export interface NewAct extends Dates {
  artist: string;
  /** Only missing when the stage was deleted from the map. */
  stageId?: number;
}

export interface Act extends NewAct {
  id: number;
  /** How many attendees want a reminder. */
  interested: number;
}

const toAct = ({ id, artist, placeId, period, interested }: Performance): Act[] => {
  const dates = datesOf(period);
  return dates ? [{ id, artist, stageId: placeId, interested, ...dates }] : [];
};

/** Soonest first. */
export const loadSchedule = ({ festivalId }: Crowd): Promise<Act[]> =>
  api.schedule.list({ festivalId }).then(({ performances }) => performances.flatMap(toAct));

const toPerformance = (act: NewAct) => ({ artist: act.artist, placeId: act.stageId, period: toPeriod(act) });

export const saveAct = (festivalId: number, id: number, act: NewAct) => api.schedule.save({ id, festivalId, ...toPerformance(act) });

export const replaceSchedule = (festivalId: number, acts: NewAct[]) =>
  api.schedule.replace({ festivalId, performances: acts.map(toPerformance) });

export const stagesOf = (places: Place[]) => places.filter(({ kind }) => kind === PlaceKind.STAGE);

const NIGHT_ENDS = 6;

/** The night after a day belongs to it, until 06:00. */
export const festivalDay = (at: Date) => startOfDay(new Date(at.getFullYear(), at.getMonth(), at.getDate(), at.getHours() - NIGHT_ENDS));

function daysBetween(first: Date, last: Date): Date[] {
  const days = [];
  for (let day = first; day <= last; day = dayAfter(day)) days.push(day);
  return days;
}

const lastMoment = ({ to }: Dates) => new Date(to.getTime() - 1);

/** The days of an event, with each night counted to the day before it, and any other day that someone plays on. */
export function festivalDays(dates: Dates | undefined, acts: Act[]): Date[] {
  const days = dates ? daysBetween(festivalDay(dates.from), festivalDay(lastMoment(dates))) : [];
  const all = [...days, ...acts.map(({ from }) => festivalDay(from))];
  return [...new Map(all.map((day) => [day.getTime(), day])).values()].sort((a, b) => a.getTime() - b.getTime());
}

/** The days of an event as a calendar has them, from midnight to midnight. */
export const calendarDays = (dates: Dates) => daysBetween(startOfDay(dates.from), startOfDay(lastMoment(dates)));

/** Why an act can't be on the schedule next to the others, after "Artist …". */
export function problemWith(act: NewAct, others: NewAct[], dates: Dates | undefined): string | undefined {
  if (act.from >= act.to) return "has to end after they start.";
  if (dates && (act.from < dates.from || act.to > dates.to)) return `plays outside the event's dates, ${formatDates(dates)}.`;
  const clash = others.find((other) => other.stageId === act.stageId && other.from < act.to && act.from < other.to);
  return clash && `is on at the same time as ${clash.artist}, who has the stage from ${formatClock(clash.from)} to ${formatClock(clash.to)}.`;
}
