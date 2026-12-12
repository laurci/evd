import { Gender, type Demographics } from "@evd/sdk";
import type { Bar } from "@/components/charts";

export const NOT_GIVEN = "Not given";

const countryNames = new Intl.DisplayNames(["en"], { type: "region" });

/** Equal five-year bands between two open ends, youngest first. */
export const AGE_BANDS = ["Under 20", "20–24", "25–29", "30–34", "35–39", "40–44", "45+"];

export const GENDERS = ["Women", "Men", "Other"];

export interface Segment {
  attendees: number;
  age: number | undefined;
  ageBand: string;
  gender: string;
  country: string;
}

function ageBand(age: number | undefined): string {
  if (age === undefined) return NOT_GIVEN;
  const index = Math.min(Math.max(Math.floor(age / 5) - 3, 0), AGE_BANDS.length - 1);
  return AGE_BANDS[index] ?? NOT_GIVEN;
}

export function countryName(code: string): string {
  return countryNames.of(code) ?? code;
}

function genderLabel(gender: Gender | undefined): string {
  switch (gender) {
    case Gender.FEMALE:
      return "Women";
    case Gender.MALE:
      return "Men";
    case Gender.OTHER:
      return "Other";
    case Gender.UNSPECIFIED:
    case undefined:
      return NOT_GIVEN;
  }
}

/** A segment's gender, for one person. */
export const ONE_OF: ReadonlyMap<string, string> = new Map([["Women", "Woman"], ["Men", "Man"], ["Other", "Other gender"]]);

/** For one person. */
export function genderWord(gender: Gender | undefined): string | undefined {
  switch (gender) {
    case Gender.FEMALE:
      return "Woman";
    case Gender.MALE:
      return "Man";
    case Gender.OTHER:
      return "Other gender";
    case Gender.UNSPECIFIED:
    case undefined:
      return undefined;
  }
}

export function toSegment(demographics: Demographics | undefined, attendees: number, year: number): Segment {
  const age = demographics?.birthYear === undefined ? undefined : year - demographics.birthYear;
  return {
    attendees,
    age,
    ageBand: ageBand(age),
    gender: genderLabel(demographics?.gender),
    country: demographics?.country ? countryName(demographics.country) : NOT_GIVEN,
  };
}

export function headcount(segments: Segment[]): number {
  return segments.reduce((sum, segment) => sum + segment.attendees, 0);
}

type Dimension = "ageBand" | "gender" | "country";

function countBy(segments: Segment[], dimension: Dimension): Map<string, number> {
  const counts = new Map<string, number>();
  for (const segment of segments) {
    counts.set(segment[dimension], (counts.get(segment[dimension]) ?? 0) + segment.attendees);
  }
  return counts;
}

/** Largest first, with the people who didn't answer last. */
export function rankedBars(segments: Segment[], dimension: Dimension): Bar[] {
  return [...countBy(segments, dimension)]
    .map(([label, value]) => ({ label, value, unknown: label === NOT_GIVEN }))
    .sort((a, b) => Number(a.unknown) - Number(b.unknown) || b.value - a.value || a.label.localeCompare(b.label));
}

export function ageBars(segments: Segment[]): Bar[] {
  const counts = countBy(segments, "ageBand");
  const bars: Bar[] = AGE_BANDS.map((label) => ({ label, value: counts.get(label) ?? 0 }));
  const unknown = counts.get(NOT_GIVEN);
  return unknown ? [...bars, { label: NOT_GIVEN, value: unknown, unknown: true }] : bars;
}

export function medianAge(segments: Segment[]): number | undefined {
  const known = segments
    .flatMap(({ age, attendees }) => (age === undefined ? [] : [{ age, attendees }]))
    .sort((a, b) => a.age - b.age);
  const half = known.reduce((sum, { attendees }) => sum + attendees, 0) / 2;
  let seen = 0;
  return known.find(({ attendees }) => (seen += attendees) >= half)?.age;
}
