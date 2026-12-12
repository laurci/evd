import { MultiSelect, type Option } from "@/components/ui/multi-select";
import { AGE_BANDS, GENDERS, NOT_GIVEN } from "@/lib/audience";
import { COMPANY, DIMENSIONS, GUEST_TYPES, SPENDING, groupBy, type Activity, type Audience, type Dimension } from "@/lib/insights";

const LABELS: Record<Dimension, string> = {
  age: "Age",
  gender: "Gender",
  country: "Country",
  type: "Guest type",
  company: "Company",
  spending: "Spending",
  place: "Went to",
  item: "Bought",
};

/** For the ones with an order of their own. The others come with the most people first. */
const ORDER: Partial<Record<Dimension, string[]>> = {
  age: [...AGE_BANDS, NOT_GIVEN],
  gender: [...GENDERS, NOT_GIVEN],
  type: GUEST_TYPES.map(({ type }) => type),
  company: COMPANY,
  spending: SPENDING,
};

function optionsOf(everyone: Activity[], dimension: Dimension, placeName: (id: number) => string): Option[] {
  const groups = groupBy(everyone, dimension);
  const order = ORDER[dimension];
  const values = order ? order.filter((value) => groups.has(value)) : [...groups.keys()].sort((a, b) => groups.get(b)!.length - groups.get(a)!.length);
  return values.map((value) => ({
    value,
    label: dimension === "place" ? placeName(Number(value)) : value,
    count: groups.get(value)?.length ?? 0,
  }));
}

/** Picks people by who they are and what they did. */
export function AudiencePicker({ everyone, audience, placeName, onChange }: {
  everyone: Activity[];
  audience: Audience;
  placeName: (id: number) => string;
  onChange: (audience: Audience) => void;
}) {
  return DIMENSIONS.map((dimension) => (
    <MultiSelect
      key={dimension}
      label={LABELS[dimension]}
      options={optionsOf(everyone, dimension, placeName)}
      chosen={audience[dimension]}
      onChange={(chosen) => onChange({ ...audience, [dimension]: chosen })}
    />
  ));
}
