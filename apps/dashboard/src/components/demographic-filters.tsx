import { Button } from "@/components/ui/button";
import { Select } from "@/components/ui/select";
import { AGE_BANDS, GENDERS, NOT_GIVEN, type Segment } from "@/lib/audience";

const ANY = "";

export const noFilter = { ageBand: ANY, gender: ANY, country: ANY };

export type DemographicFilter = typeof noFilter;

export function isFiltered(filter: DemographicFilter): boolean {
  return Object.values(filter).some((value) => value !== ANY);
}

export function matches(filter: DemographicFilter, segment: Segment): boolean {
  return (
    (filter.ageBand === ANY || segment.ageBand === filter.ageBand) &&
    (filter.gender === ANY || segment.gender === filter.gender) &&
    (filter.country === ANY || segment.country === filter.country)
  );
}

function Filter({ label, any, value, options, onChange }: {
  label: string;
  any: string;
  value: string;
  options: string[];
  onChange: (value: string) => void;
}) {
  return (
    <Select aria-label={label} value={value} onChange={(e) => onChange(e.target.value)}>
      <option value={ANY}>{any}</option>
      {options.map((option) => (
        <option key={option}>{option}</option>
      ))}
    </Select>
  );
}

export function DemographicFilters({ filter, countries, onChange }: {
  filter: DemographicFilter;
  countries: string[];
  onChange: (filter: DemographicFilter) => void;
}) {
  return (
    <div className="mb-3 flex flex-wrap gap-2">
      <Filter
        label="Age"
        any="All ages"
        value={filter.ageBand}
        options={[...AGE_BANDS, NOT_GIVEN]}
        onChange={(ageBand) => onChange({ ...filter, ageBand })}
      />
      <Filter
        label="Gender"
        any="All genders"
        value={filter.gender}
        options={[...GENDERS, NOT_GIVEN]}
        onChange={(gender) => onChange({ ...filter, gender })}
      />
      <Filter
        label="Country"
        any="All countries"
        value={filter.country}
        options={countries}
        onChange={(country) => onChange({ ...filter, country })}
      />
      {isFiltered(filter) && (
        <Button variant="ghost" onClick={() => onChange(noFilter)}>
          Clear filters
        </Button>
      )}
    </div>
  );
}
