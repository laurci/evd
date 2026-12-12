import { ChargeStatus, PlaceKind, timestampDate, timestampFromDate, type ChargeLine, type Group, type Merchant, type Place } from "@evd/sdk";
import type { Crowd } from "@/lib/api";
import { toSegment, type Segment } from "@/lib/audience";
import { isPaired } from "@/lib/bracelets";
import { dayAfter, startOfDay, toStay, type Stay } from "@/lib/history";
import { loadPlaces } from "@/lib/places";

const HOUR = 3_600_000;

/** An approved payment. */
export interface Purchase {
  at: Date;
  merchantId: number;
  cents: number;
  /** Empty when the merchant charged a fixed amount. */
  lines: ChargeLine[];
}

export interface Guest {
  id: string;
  name: string;
  photoId: string | undefined;
  segment: Segment;
  groups: Group[];
  /** Oldest first. */
  stays: Stay[];
  /** Newest first. */
  purchases: Purchase[];
}

/** Everything known about everyone with a paired bracelet. */
export interface Insights {
  guests: Guest[];
  places: Place[];
  merchants: Merchant[];
  groups: Group[];
  /** On which someone was there or paid, oldest first. */
  days: Date[];
}

export async function loadInsights(crowd: Crowd): Promise<Insights> {
  const { api, festivalId } = crowd;
  const [{ bracelets }, history, { charges }, { groups }, { merchants }, places] = await Promise.all([
    api.bracelets.list({ festivalId }),
    api.bracelets.history({ festivalId, from: timestampFromDate(new Date(0)), to: timestampFromDate(new Date()) }),
    api.payments.listCharges({ festivalId }),
    api.groups.list({ festivalId }),
    api.payments.listMerchants({ festivalId }),
    loadPlaces(crowd),
  ]);
  const stays = new Map(history.bracelets.map(({ bracelet, visits }) => [bracelet, visits.flatMap(toStay)]));
  const purchases = new Map<string, Purchase[]>();
  for (const { status, bracelet, createdAt, merchantId, amountCents, lines } of charges) {
    if (status !== ChargeStatus.APPROVED || !bracelet || !createdAt) continue;
    const purchase = { at: timestampDate(createdAt), merchantId, cents: amountCents, lines };
    const earlier = purchases.get(bracelet);
    if (earlier) earlier.push(purchase);
    else purchases.set(bracelet, [purchase]);
  }
  const groupsOf = new Map<string, Group[]>();
  for (const group of groups) {
    for (const member of group.members) groupsOf.set(member, [...(groupsOf.get(member) ?? []), group]);
  }
  const year = new Date().getFullYear();
  const guests = bracelets.filter(isPaired).map(({ id, displayName, photoId, demographics }) => ({
    id,
    name: displayName,
    photoId,
    segment: toSegment(demographics, 1, year),
    groups: groupsOf.get(id) ?? [],
    stays: stays.get(id) ?? [],
    purchases: purchases.get(id) ?? [],
  }));
  const days = new Set(
    guests.flatMap((guest) => [...guest.stays.map(({ from }) => from), ...guest.purchases.map(({ at }) => at)].map((at) => startOfDay(at).getTime())),
  );
  return { guests, places, merchants, groups, days: [...days].sort((a, b) => a - b).map((day) => new Date(day)) };
}

export const DAY_PARTS = [
  { key: "morning", label: "Morning, 6–12", from: 6, to: 12 },
  { key: "afternoon", label: "Afternoon, 12–18", from: 12, to: 18 },
  { key: "evening", label: "Evening, 18–24", from: 18, to: 24 },
  { key: "night", label: "Night, 0–6", from: 0, to: 6 },
];

/** When to look at. Undefined is always. */
export interface Time {
  day: Date | undefined;
  part: string | undefined;
}

type Window = [from: Date, to: Date];

function windowsOf(days: Date[], { day, part }: Time): Window[] | undefined {
  if (!day && !part) return undefined;
  const hours = DAY_PARTS.find(({ key }) => key === part);
  return (day ? [day] : days).map((day) => {
    const at = (hour: number) => new Date(day.getFullYear(), day.getMonth(), day.getDate(), hour);
    return hours ? [at(hours.from), at(hours.to)] : [day, dayAfter(day)];
  });
}

function clip(stays: Stay[], windows: Window[]): Stay[] {
  return stays.flatMap(({ placeId, from, to }) =>
    windows.flatMap(([start, end]) => {
      const [since, until] = [from > start ? from : start, to < end ? to : end];
      const ms = until.getTime() - since.getTime();
      return ms > 0 ? [{ placeId, from: since, to: until, ms }] : [];
    }),
  );
}

/** What kind of guest someone is, from where they spend their time. */
export const GUEST_TYPES: { type: string; one: string; kind?: PlaceKind; meaning: string }[] = [
  { type: "Stage fans", one: "Stage fan", kind: PlaceKind.STAGE, meaning: "Far more of their time at stages than the average guest" },
  { type: "Bar regulars", one: "Bar regular", kind: PlaceKind.BAR, meaning: "Far more of their time at bars than the average guest" },
  { type: "Foodies", one: "Foodie", kind: PlaceKind.FOOD, meaning: "Far more of their time at food stands than the average guest" },
  { type: "Shoppers", one: "Shopper", kind: PlaceKind.SHOP, meaning: "Far more of their time at shops than the average guest" },
  { type: "Campers", one: "Camper", kind: PlaceKind.CAMPING, meaning: "Far more of their time at the camping than the average guest" },
  { type: "Explorers", one: "Explorer", meaning: "No favorite kind of place, and more different places than most" },
  { type: "All-rounders", one: "All-rounder", meaning: "A bit of everything, like the average guest" },
];

/** For one person. */
export const guestType = (type: string) => GUEST_TYPES.find((each) => each.type === type)?.one ?? type;

/** How much more of their time than the average guest someone spends at a kind of place to be named after it. */
const FAR_MORE = 0.1;

/** The share of payers who count as big spenders. */
const BIG_SPENDERS = 0.2;

export const SPENDING = ["Big spenders", "Other buyers", "Never paid"];
export const COMPANY = ["In a group", "On their own"];

/** What someone did in the chosen time. */
export interface Activity extends Guest {
  ms: number;
  msAt: ReadonlyMap<number, number>;
  cents: number;
  /** How many of each item they bought, by its name, so that the same drink from two bars counts as one. */
  units: ReadonlyMap<string, number>;
  centsOn: ReadonlyMap<string, number>;
  type: string;
  spending: string;
}

export const sum = (values: Iterable<number>) => {
  let total = 0;
  for (const value of values) total += value;
  return total;
};

export const mean = (values: number[]) => (values.length === 0 ? 0 : sum(values) / values.length);

export function quantile(values: number[], share: number): number {
  const sorted = [...values].sort((a, b) => a - b);
  return sorted[Math.min(sorted.length - 1, Math.floor(sorted.length * share))] ?? 0;
}

/** Adds up by key. */
export function tally<K>(entries: Iterable<readonly [K, number]>): Map<K, number> {
  const totals = new Map<K, number>();
  for (const [key, value] of entries) totals.set(key, (totals.get(key) ?? 0) + value);
  return totals;
}

/** Largest first. */
export const ranked = <K>(totals: ReadonlyMap<K, number>): [K, number][] => [...totals].sort((a, b) => b[1] - a[1]);

/** Everyone who was there or paid in the chosen time, and what they did in it. */
export function activitiesIn({ guests, places, days }: Pick<Insights, "guests" | "places" | "days">, time: Time): Activity[] {
  const windows = windowsOf(days, time);
  const present = guests.flatMap((guest) => {
    const stays = windows ? clip(guest.stays, windows) : guest.stays;
    const purchases = windows ? guest.purchases.filter(({ at }) => windows.some(([from, to]) => from <= at && at < to)) : guest.purchases;
    if (stays.length === 0 && purchases.length === 0) return [];
    const lines = purchases.flatMap((purchase) => purchase.lines);
    return [{
      ...guest,
      stays,
      purchases,
      ms: sum(stays.map(({ ms }) => ms)),
      msAt: tally(stays.map(({ placeId, ms }) => [placeId, ms])),
      cents: sum(purchases.map(({ cents }) => cents)),
      units: tally(lines.map(({ name, quantity }) => [name, quantity])),
      centsOn: tally(lines.map(({ name, quantity, priceCents }) => [name, quantity * priceCents])),
    }];
  });

  const kinds = new Map(places.map(({ id, kind }) => [id, kind]));
  const shares = present.map(({ ms, msAt }) => tally([...msAt].map(([place, at]) => [kinds.get(place), ms === 0 ? 0 : at / ms])));
  const usual = GUEST_TYPES.map(({ kind }) => (kind === undefined ? Infinity : mean(shares.map((share) => share.get(kind) ?? 0))));
  const manyPlaces = quantile(present.map(({ msAt }) => msAt.size), 0.75);
  const typeOf = (share: ReadonlyMap<PlaceKind | undefined, number>, visited: number) => {
    const extra = GUEST_TYPES.map(({ kind }, i) => (kind === undefined ? -Infinity : (share.get(kind) ?? 0) - usual[i]!));
    const most = extra.reduce((best, more, i) => (more > extra[best]! ? i : best), 0);
    if (extra[most]! >= FAR_MORE) return GUEST_TYPES[most]!.type;
    return visited > manyPlaces ? "Explorers" : "All-rounders";
  };
  const big = quantile(present.map(({ cents }) => cents).filter((cents) => cents > 0), 1 - BIG_SPENDERS);
  return present.map((activity, i) => ({
    ...activity,
    type: typeOf(shares[i]!, activity.msAt.size),
    spending: activity.cents === 0 ? "Never paid" : activity.cents >= big ? "Big spenders" : "Other buyers",
  }));
}

export const DIMENSIONS = ["age", "gender", "country", "type", "company", "spending", "place", "item"] as const;

export type Dimension = (typeof DIMENSIONS)[number];

/** Any of the chosen values in every dimension that has some. */
export type Audience = Record<Dimension, string[]>;

export const EVERYONE: Audience = { age: [], gender: [], country: [], type: [], company: [], spending: [], place: [], item: [] };

/** Where someone belongs. Places are IDs. */
export function valuesOf(activity: Activity, dimension: Dimension): string[] {
  switch (dimension) {
    case "age":
      return [activity.segment.ageBand];
    case "gender":
      return [activity.segment.gender];
    case "country":
      return [activity.segment.country];
    case "type":
      return [activity.type];
    case "company":
      return [activity.groups.length > 0 ? "In a group" : "On their own"];
    case "spending":
      return [activity.spending];
    case "place":
      return [...activity.msAt.keys()].map(String);
    case "item":
      return [...activity.units.keys()];
  }
}

export const isEveryone = (audience: Audience) => DIMENSIONS.every((dimension) => audience[dimension].length === 0);

export const fits = (audience: Audience, activity: Activity) =>
  DIMENSIONS.every(
    (dimension) => audience[dimension].length === 0 || valuesOf(activity, dimension).some((value) => audience[dimension].includes(value)),
  );

/** People by the values they have. Someone who went to two places is in both. */
export function groupBy(activities: Activity[], dimension: Dimension): Map<string, Activity[]> {
  const groups = new Map<string, Activity[]>();
  for (const activity of activities) {
    for (const value of valuesOf(activity, dimension)) {
      const group = groups.get(value);
      if (group) group.push(activity);
      else groups.set(value, [activity]);
    }
  }
  return groups;
}

export const shareOf = (activities: Activity[], has: (activity: Activity) => boolean) =>
  activities.length === 0 ? 0 : activities.filter(has).length / activities.length;

export const average = (activities: Activity[], of: (activity: Activity) => number) => mean(activities.map(of));

/** Which part of their time someone spends at a place. */
export const timeShareAt = ({ ms, msAt }: Activity, place: number) => (ms === 0 ? 0 : (msAt.get(place) ?? 0) / ms);

/** A festival day starts in the morning and ends late at night. */
export const HOURS = Array.from({ length: 24 }, (_, i) => (i + 6) % 24);

/** The day that a night belongs to: until 6 in the morning, it's still the one before. */
export const festivalDay = (at: Date) => startOfDay(new Date(at.getTime() - (HOURS[0] ?? 0) * HOUR));

export const hourLabel = (hour: number) => `${String(hour).padStart(2, "0")}:00`;

/** Cuts a stay into the hours of the day that it covers. */
function hoursOf({ from, to }: Stay): { at: number; hour: number; ms: number }[] {
  const pieces = [];
  for (let at = from.getTime(); at < to.getTime(); ) {
    const start = new Date(at);
    const next = Math.min(to.getTime(), new Date(start.getFullYear(), start.getMonth(), start.getDate(), start.getHours() + 1).getTime());
    pieces.push({ at, hour: start.getHours(), ms: next - at });
    at = next;
  }
  return pieces;
}

/** How many of these people were at each place at every hour of the day, on an average day. `everyone` says on which days it was open. */
export function peopleByHour(activities: Activity[], everyone: Activity[]): (place?: number) => number[] {
  const open = new Set(everyone.flatMap(({ stays }) => stays.flatMap((stay) => hoursOf(stay).map(({ at }) => Math.floor(at / HOUR)))));
  const days = tally([...open].map((hour) => [new Date(hour * HOUR).getHours(), 1]));
  const ms = tally(
    activities.flatMap(({ stays }) =>
      stays.flatMap((stay) => hoursOf(stay).flatMap(({ hour, ms }) => [[`${stay.placeId} ${hour}`, ms], [`all ${hour}`, ms]] as const)),
    ),
  );
  return (place) => HOURS.map((hour) => (ms.get(`${place ?? "all"} ${hour}`) ?? 0) / HOUR / (days.get(hour) ?? 1));
}

/** In the order of `HOURS`. */
export function spendingByHour(activities: Activity[]): number[] {
  const cents = tally(activities.flatMap(({ purchases }) => purchases.map(({ at, cents }) => [at.getHours(), cents] as const)));
  return HOURS.map((hour) => cents.get(hour) ?? 0);
}

/** Two items that the same people buy. */
export interface Pair {
  items: [string, string];
  /** How many bought both. */
  people: number;
  /** How many times as many that is as if one had nothing to do with the other. */
  lift: number;
}

/** Fewer people than this say nothing about the others like them, and too much about themselves. */
export const MIN_PEOPLE = 5;

/** Strongest first. */
export function boughtTogether(activities: Activity[]): Pair[] {
  const buyers = tally(activities.flatMap(({ units }) => [...units.keys()].map((item) => [item, 1] as const)));
  const both = new Map<string, Pair>();
  for (const { units } of activities) {
    const items = [...units.keys()].sort();
    items.forEach((a, i) =>
      items.slice(i + 1).forEach((b) => {
        const key = JSON.stringify([a, b]);
        const pair = both.get(key);
        if (pair) pair.people++;
        else both.set(key, { items: [a, b], people: 1, lift: 0 });
      }),
    );
  }
  return [...both.values()]
    .filter(({ people }) => people >= MIN_PEOPLE)
    .map((pair) => ({ ...pair, lift: (pair.people * activities.length) / (buyers.get(pair.items[0])! * buyers.get(pair.items[1])!) }))
    .sort((a, b) => b.lift - a.lift || b.people - a.people);
}

const STEP = 5 * 60_000;

export interface Togetherness {
  /** Which part of their time the members spend at the same place as another one. */
  share: number;
  /** For how long two of them were at the same place, by both IDs in either order. */
  msWith: (a: string, b: string) => number;
  /** The same for one of them and anyone else. */
  shareOf: (id: string) => number;
}

export function togetherness(members: Pick<Guest, "id" | "stays">[]): Togetherness {
  const at = new Map<string, string[]>();
  for (const { id, stays } of members) {
    for (const { placeId, from, to } of stays) {
      for (let step = Math.ceil(from.getTime() / STEP); step * STEP < to.getTime(); step++) {
        const spot = `${step} ${placeId}`;
        const there = at.get(spot);
        if (there) there.push(id);
        else at.set(spot, [id]);
      }
    }
  }
  const [all, accompanied, pairs] = [new Map<string, number>(), new Map<string, number>(), new Map<string, number>()];
  const add = (counts: Map<string, number>, key: string) => counts.set(key, (counts.get(key) ?? 0) + 1);
  for (const there of at.values()) {
    for (const id of there) {
      add(all, id);
      if (there.length === 1) continue;
      add(accompanied, id);
      for (const other of there) if (other !== id) add(pairs, `${id} ${other}`);
    }
  }
  const steps = sum(all.values());
  return {
    share: steps === 0 ? 0 : sum(accompanied.values()) / steps,
    msWith: (a, b) => (pairs.get(`${a} ${b}`) ?? 0) * STEP,
    shareOf: (id) => (accompanied.get(id) ?? 0) / Math.max(1, all.get(id) ?? 0),
  };
}

/** Every item sold or for sale, by name. */
export function itemNames({ merchants, guests }: Insights): string[] {
  const names = [
    ...merchants.flatMap(({ items }) => items.map(({ name }) => name)),
    ...guests.flatMap(({ purchases }) => purchases.flatMap(({ lines }) => lines.map(({ name }) => name))),
  ];
  return [...new Set(names)].sort((a, b) => a.localeCompare(b));
}
