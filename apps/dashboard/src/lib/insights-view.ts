import { useCallback, useMemo } from "react";
import { useSearchParams } from "react-router";
import { AGE_BANDS, NOT_GIVEN } from "@/lib/audience";
import { DIMENSIONS, EVERYONE, type Audience, type Dimension, type Time } from "@/lib/insights";

export const TABS = [
  { value: "profile", label: "Profile" },
  { value: "places", label: "Places" },
  { value: "purchases", label: "Purchases" },
  { value: "behavior", label: "Behavior" },
  { value: "groups", label: "Groups" },
  { value: "people", label: "People" },
] as const;

export type Tab = (typeof TABS)[number]["value"];

/** What the Insights page shows. It's all in the address, so that a link brings someone else to the same view. */
export interface View {
  tab: Tab;
  time: Time;
  audience: Audience;
  /** Whom they're compared with. Null for everyone else. */
  versus: Audience | null;
}

/** The second audience has the same names with this in front. */
const VERSUS = "vs-";

const readAudience = (params: URLSearchParams, prefix = "") =>
  Object.fromEntries(DIMENSIONS.map((dimension) => [dimension, params.getAll(prefix + dimension)])) as Audience;

function writeAudience(params: URLSearchParams, audience: Partial<Audience>, prefix = "") {
  for (const dimension of DIMENSIONS) {
    for (const value of audience[dimension] ?? []) params.append(prefix + dimension, value);
  }
}

const twoDigits = (n: number) => String(n).padStart(2, "0");
export const dayKey = (day: Date) => `${day.getFullYear()}-${twoDigits(day.getMonth() + 1)}-${twoDigits(day.getDate())}`;

function readDay(text: string | null): Date | undefined {
  const day = text ? new Date(`${text}T00:00`) : undefined;
  return day && !Number.isNaN(day.getTime()) ? day : undefined;
}

function write({ tab, time, audience, versus }: View): URLSearchParams {
  const params = new URLSearchParams();
  if (tab !== "profile") params.set("tab", tab);
  if (time.day) params.set("day", dayKey(time.day));
  if (time.part) params.set("part", time.part);
  writeAudience(params, audience);
  if (versus) {
    params.set("compare", "audience");
    writeAudience(params, versus, VERSUS);
  }
  return params;
}

/** A link to everything about these people. */
export function insightsUrl(audience: Partial<Audience>, tab: Tab = "profile"): string {
  const params = new URLSearchParams();
  if (tab !== "profile") params.set("tab", tab);
  writeAudience(params, audience);
  return `/insights?${params}`;
}

/** A link to everything about a place. */
export const placeUrl = (id: number) => `/insights/places/${id}`;

export function useInsightsView() {
  const [params, setParams] = useSearchParams();
  const view = useMemo(
    (): View => ({
      tab: TABS.find(({ value }) => value === params.get("tab"))?.value ?? "profile",
      time: { day: readDay(params.get("day")), part: params.get("part") ?? undefined },
      audience: readAudience(params),
      versus: params.get("compare") === "audience" ? readAudience(params, VERSUS) : null,
    }),
    [params],
  );
  const change = useCallback((changes: Partial<View>) => setParams(write({ ...view, ...changes })), [view, setParams]);
  /** Adds someone's trait to the audience, or takes it out again. */
  const toggle = useCallback(
    (dimension: Dimension, value: string) => {
      const chosen = view.audience[dimension];
      const next = chosen.includes(value) ? chosen.filter((other) => other !== value) : [...chosen, value];
      change({ audience: { ...view.audience, [dimension]: next } });
    },
    [view, change],
  );
  return { view, change, toggle };
}

const either = new Intl.ListFormat("en", { type: "disjunction" });

const startLower = (text: string) => text.charAt(0).toLowerCase() + text.slice(1);

const GENDER_PHRASES = new Map([["Other", "people of another gender"], [NOT_GIVEN, "people who gave no gender"]]);

/** "women aged 20–24 from Hungary or Italy who bought Lemonade". */
export function describe(audience: Partial<Audience>, placeName: (id: number) => string = String): string {
  const { age, gender, country, type, company, spending, place, item } = { ...EVERYONE, ...audience };
  const list = (values: string[], say: (value: string) => string = (value) => value) => (values.length > 0 ? either.format(values.map(say)) : undefined);
  const did = [
    list(type) && `are ${list(type, startLower)}`,
    list(spending) && (spending.length === 1 && spending[0] === "Never paid" ? "never paid" : `are ${list(spending, (each) => (each === "Never paid" ? "people who never paid" : startLower(each)))}`),
    list(place) && `went to ${list(place, (id) => placeName(Number(id)))}`,
    list(item) && `bought ${list(item)}`,
  ].filter(Boolean);
  return [
    list(gender, (each) => GENDER_PHRASES.get(each) ?? startLower(each)) ?? "people",
    list(age) && `${age.length === 1 && age[0] === AGE_BANDS[0] ? "" : "aged "}${list(age, (band) => (band === NOT_GIVEN ? "unknown" : startLower(band)))}`,
    list(country) && `from ${list(country, (name) => (name === NOT_GIVEN ? "an unknown country" : name))}`,
    list(company, startLower),
    did.length > 0 && `who ${did.join(" and ")}`,
  ]
    .filter(Boolean)
    .join(" ");
}
