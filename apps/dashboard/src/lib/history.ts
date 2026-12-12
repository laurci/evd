import { BraceletSchema, create, timestampDate, timestampFromDate, type Bracelet, type EvdClient, type Visit } from "@evd/sdk";
import type { LocatedBracelet } from "@/lib/locations";
import { loadPlaces } from "@/lib/places";
import type { Trail } from "@/lib/routes";

const MINUTE = 60_000;

/** From when until when someone was nearest to a place. */
export interface Stay {
  placeId: number;
  from: Date;
  to: Date;
  ms: number;
}

export function toStay({ placeId, arrivedAt, leftAt }: Visit): Stay[] {
  if (!arrivedAt || !leftAt) return [];
  const [from, to] = [timestampDate(arrivedAt), timestampDate(leftAt)];
  return [{ placeId, from, to, ms: to.getTime() - from.getTime() }];
}

export interface PastBracelet {
  bracelet: Bracelet;
  stays: Stay[];
}

export interface PastDay {
  /** Everyone who was heard, and where. */
  people: PastBracelet[];
  /** How much of the day is over, at least one. */
  minutes: number;
}

/** Days start at midnight, where the person at this computer is. */
export const startOfDay = (at: Date) => new Date(at.getFullYear(), at.getMonth(), at.getDate());

export const dayAfter = (day: Date) => new Date(day.getFullYear(), day.getMonth(), day.getDate() + 1);

/** Not always 1440: clocks change twice a year. */
export const minutesOf = (day: Date) => (dayAfter(day).getTime() - day.getTime()) / MINUTE;

export const atMinute = (day: Date, minute: number) => new Date(day.getTime() + minute * MINUTE);

/** The days on which an event's basestations heard bracelets, oldest first. */
export async function loadDays(crowd: EvdClient, festivalId: number): Promise<Date[]> {
  const places = await loadPlaces();
  const placeIds = places.filter((place) => place.festivalId === festivalId).map(({ id }) => id);
  const { quarterHours } = await crowd.bracelets.historyTimes({ placeIds });
  const days = quarterHours.map((start) => startOfDay(timestampDate(start)));
  return [...new Map(days.map((day) => [day.getTime(), day])).values()];
}

export async function loadDay(crowd: EvdClient, day: Date): Promise<PastDay> {
  const [past, { bracelets: known }] = await Promise.all([
    crowd.bracelets.history({ from: timestampFromDate(day), to: timestampFromDate(dayAfter(day)) }),
    crowd.bracelets.list({}),
  ]);
  const byId = new Map(known.map((bracelet) => [bracelet.id, bracelet]));
  return {
    people: past.bracelets.map(({ bracelet: id, visits }) => ({
      bracelet: byId.get(id) ?? create(BraceletSchema, { id }),
      stays: visits.flatMap(toStay),
    })),
    minutes: Math.max(1, Math.min(minutesOf(day), Math.ceil((Date.now() - day.getTime()) / MINUTE))),
  };
}

export function whereAt(people: PastBracelet[], at: Date): LocatedBracelet[] {
  return people.map(({ bracelet, stays }) => ({ bracelet, placeId: stays.find(({ from, to }) => from <= at && at < to)?.placeId }));
}

/** Where everyone went after one moment and up to another, from where they were at first. */
export function trailsBetween(people: PastBracelet[], after: Date, until: Date): Trail[] {
  return people.map(({ bracelet, stays }) => {
    const before = stays.filter(({ from }) => from <= after).length;
    const placeIds = stays.slice(Math.max(0, before - 1)).filter(({ from }) => from <= until).map(({ placeId }) => placeId);
    return { bracelet: bracelet.id, placeIds };
  });
}

/** How many people were near one of these places, at every minute of a day. */
export function crowdByMinute(people: PastBracelet[], places: ReadonlySet<number>, day: Date, minutes: number): number[] {
  const changes = new Array<number>(minutes + 1).fill(0);
  const minuteOf = (at: Date) => Math.min(minutes, Math.max(0, Math.ceil((at.getTime() - day.getTime()) / MINUTE)));
  for (const { placeId, from, to } of people.flatMap(({ stays }) => stays)) {
    if (!places.has(placeId)) continue;
    changes[minuteOf(from)]!++;
    changes[minuteOf(to)]!--;
  }
  let crowd = 0;
  return changes.slice(0, minutes).map((change) => (crowd += change));
}

export const busiestMinute = (crowd: number[]) => crowd.reduce((best, count, minute) => (count > crowd[best]! ? minute : best), 0);
