import { PlaceKind, type Place } from "@evd/sdk";
import { NOT_GIVEN } from "@/lib/audience";
import { formatCents, formatDuration, formatPercent } from "@/lib/format";
import { EVERYONE, groupBy, mean, timeShareAt, type Activity, type Audience } from "@/lib/insights";

/** People who have something in common. */
export interface Crew {
  /** Starts a sentence: "Women 20–24". */
  label: string;
  audience: Audience;
  people: Activity[];
}

/** Smaller ones make for flukes. */
const MIN_CREW = 12;

const ageLabel = (band: string) => (band.startsWith("Under") ? `People ${band.toLowerCase()}` : `People aged ${band}`);

const bandAfter = (people: string, band: string) => `${people} ${band.startsWith("Under") ? band.toLowerCase() : band}`;

/** Everyone by age, gender, age and gender, country, and whether they're in a group. */
export function crewsOf(activities: Activity[]): Crew[] {
  const by = (dimension: "age" | "gender" | "country" | "company", label: (value: string) => string) =>
    [...groupBy(activities, dimension)]
      .filter(([value]) => value !== NOT_GIVEN)
      .map(([value, people]) => ({ label: label(value), audience: { ...EVERYONE, [dimension]: [value] }, people }));
  const genders = by("gender", (gender) => (gender === "Other" ? "People of another gender" : gender));
  return [
    ...by("age", ageLabel),
    ...genders,
    ...genders.flatMap(({ label, audience, people }) =>
      [...groupBy(people, "age")]
        .filter(([band]) => band !== NOT_GIVEN)
        .map(([band, people]) => ({ label: bandAfter(label, band), audience: { ...audience, age: [band] }, people })),
    ),
    ...by("country", (country) => `People from ${country}`),
    ...by("company", (company) => (company === "In a group" ? "People in a group" : "People on their own")),
  ].filter(({ people }) => people.length >= MIN_CREW);
}

/** Something to compare people by. */
export interface Trait {
  id: string;
  about: "item" | "place" | "behavior";
  of: (activity: Activity) => number;
  format: (value: number) => string;
  /** After who it's about: "are 2.1× as likely to buy Lemonade". */
  say: (ratio: number) => string;
  /** The least difference worth mentioning, in the trait's own unit. */
  least: number;
}

const times = (ratio: number) => `${ratio.toFixed(1)}×`;
const less = (ratio: number) => formatPercent(1 - ratio);

export const buys = (item: string): Trait => ({
  id: `item ${item}`,
  about: "item",
  of: ({ units }) => Number(units.has(item)),
  format: formatPercent,
  say: (ratio) => (ratio > 1 ? `are ${times(ratio)} as likely to buy ${item}` : `are ${less(ratio)} less likely to buy ${item}`),
  least: 0.05,
});

export const goesTo = ({ id, name }: Place): Trait => ({
  id: `place ${id}`,
  about: "place",
  of: (activity) => timeShareAt(activity, id),
  format: (share) => `${formatPercent(share)} of their time`,
  say: (ratio) => (ratio > 1 ? `spend ${times(ratio)} as much of their time at ${name}` : `spend ${less(ratio)} less of their time at ${name}`),
  least: 0.02,
});

const BEHAVIOR: Trait[] = [
  {
    id: "stay",
    about: "behavior",
    of: ({ ms }) => ms,
    format: formatDuration,
    say: (ratio) => (ratio > 1 ? `stay ${times(ratio)} as long` : `stay ${less(ratio)} shorter`),
    least: 20 * 60_000,
  },
  {
    id: "spend",
    about: "behavior",
    of: ({ cents }) => cents,
    format: formatCents,
    say: (ratio) => (ratio > 1 ? `spend ${times(ratio)} as much money` : `spend ${less(ratio)} less money`),
    least: 500,
  },
  {
    id: "pay",
    about: "behavior",
    of: ({ cents }) => Number(cents > 0),
    format: formatPercent,
    say: (ratio) => (ratio > 1 ? `are ${times(ratio)} as likely to buy anything` : `are ${less(ratio)} less likely to buy anything`),
    least: 0.05,
  },
];

/** Everyone has to go there, so it says nothing about what they like. */
export const isNeeded = ({ kind }: Place) => kind === PlaceKind.ENTRANCE || kind === PlaceKind.TOILETS;

export const traitsOf = (places: Place[], items: string[]): Trait[] => [
  ...items.map(buys),
  ...places.filter((place) => !isNeeded(place)).map(goesTo),
  ...BEHAVIOR,
];

export interface Finding {
  crew: Crew;
  trait: Trait;
  value: number;
  others: number;
  /** How far apart they are, in standard errors. */
  z: number;
}

/** The chance of a difference this big either way if there were none, from Abramowitz and Stegun 7.1.26. */
function chanceOf(z: number): number {
  const x = Math.abs(z) / Math.SQRT2;
  const t = 1 / (1 + 0.3275911 * x);
  return t * (0.254829592 + t * (-0.284496736 + t * (1.421413741 + t * (-1.453152027 + t * 1.061405429)))) * Math.exp(-x * x);
}

/** Both against each other, with the spread of them all. For shares this is the two-proportion z-test. */
export function difference(people: Activity[], others: Activity[], { of }: Pick<Trait, "of">): Pick<Finding, "value" | "others" | "z"> {
  const [mine, theirs] = [people.map(of), others.map(of)];
  const [value, other] = [mean(mine), mean(theirs)];
  const all = [...mine, ...theirs];
  const middle = mean(all);
  const error = Math.sqrt(mean(all.map((each) => (each - middle) ** 2)) * (1 / mine.length + 1 / theirs.length));
  return { value, others: other, z: error > 0 ? (value - other) / error : 0 };
}

/** Out of all findings, how many may be flukes: one in a hundred. */
const FALSE_ALARMS = 0.01;
const LEAST_RATIO = 1.25;

const matters = ({ value, others, trait }: Finding): boolean => {
  const ratio = value / others;
  return Math.abs(value - others) >= trait.least && (ratio >= LEAST_RATIO || ratio <= 1 / LEAST_RATIO);
};

/** Keeps what is hardly a coincidence, given how many differences were looked at (Benjamini–Hochberg), and big enough to matter. */
function believable(findings: Finding[]): Finding[] {
  const sorted = [...findings].sort((a, b) => Math.abs(b.z) - Math.abs(a.z));
  const kept = sorted.reduce((kept, { z }, i) => (chanceOf(z) <= (FALSE_ALARMS * (i + 1)) / sorted.length ? i + 1 : kept), 0);
  return sorted.slice(0, kept).filter(matters);
}

/** One in twenty of these would look this different by chance alone. */
const WEAK = 0.05;

/** How one audience differs from another, most certain first: what is hardly a coincidence, and what might be one. */
export function differences(crew: Crew, others: Activity[], traits: Trait[]): { sure: Finding[]; weak: Finding[] } {
  if (crew.people.length < MIN_CREW || others.length < MIN_CREW) return { sure: [], weak: [] };
  const found = traits.map((trait) => ({ crew, trait, ...difference(crew.people, others, trait) }));
  const sure = believable(found);
  const weak = found.filter((finding) => !sure.includes(finding) && matters(finding) && chanceOf(finding.z) <= WEAK);
  return { sure, weak: weak.sort((a, b) => Math.abs(b.z) - Math.abs(a.z)) };
}

/** Which people among these differ the most from the rest of them. Every trait comes once, with whoever it fits best. */
export function standouts(activities: Activity[], traits: Trait[], perCrew = 2): Finding[] {
  const found = crewsOf(activities).flatMap((crew) => {
    const members = new Set(crew.people);
    const others = activities.filter((activity) => !members.has(activity));
    if (others.length < MIN_CREW) return [];
    return traits.map((trait) => ({ crew, trait, ...difference(crew.people, others, trait) }));
  });
  const [seen, mentions] = [new Set<string>(), new Map<string, number>()];
  return believable(found).filter(({ crew, trait }) => {
    const mentioned = mentions.get(crew.label) ?? 0;
    if (seen.has(trait.id) || mentioned >= perCrew) return false;
    seen.add(trait.id);
    mentions.set(crew.label, mentioned + 1);
    return true;
  });
}

/** Who does this more than everyone else, keenest first. */
export function keenest(activities: Activity[], trait: Trait): Finding[] {
  const found = crewsOf(activities).map((crew) => {
    const members = new Set(crew.people);
    return { crew, trait, ...difference(crew.people, activities.filter((activity) => !members.has(activity)), trait) };
  });
  return believable(found).filter(({ z }) => z > 0).sort((a, b) => b.value - a.value);
}
