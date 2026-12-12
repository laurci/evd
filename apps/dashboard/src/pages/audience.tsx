import { useState } from "react";
import { ChartColumn, SearchX, TriangleAlert } from "lucide-react";
import { BarList, ColumnChart } from "@/components/charts";
import { EmptyState } from "@/components/empty-state";
import { PageHeader } from "@/components/layout";
import { StatTile } from "@/components/stat-tile";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { Select } from "@/components/ui/select";
import { api } from "@/lib/api";
import { AGE_BANDS, GENDERS, NOT_GIVEN, ageBars, headcount, medianAge, rankedBars, toSegment } from "@/lib/audience";
import { useApi } from "@/lib/use-api";

const loadAudience = () => api.attendees.audience({});

const ANY = "";
const noFilter = { ageBand: ANY, gender: ANY, country: ANY };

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

export function Audience() {
  const audience = useApi(loadAudience);
  const [filter, setFilter] = useState(noFilter);

  const header = <PageHeader title="Audience" description="Who's coming, from the profiles people fill in when they sign up." />;

  if (audience.status !== "ready") {
    return (
      <>
        {header}
        {audience.status === "error" && (
          <Card>
            <EmptyState
              icon={TriangleAlert}
              title="Couldn't load the audience"
              description="The API didn't answer. This page tries again every 30 seconds."
            />
          </Card>
        )}
      </>
    );
  }

  const { accounts, cohorts } = audience.data;
  const year = new Date().getFullYear();
  const everyone = cohorts.map((cohort) => toSegment(cohort, year));
  const profiles = headcount(everyone);

  if (profiles === 0) {
    return (
      <>
        {header}
        <Card>
          <EmptyState
            icon={ChartColumn}
            title="No profiles yet"
            description={`${accounts} signed up so far. Charts appear once someone fills in their profile in the app.`}
          />
        </Card>
      </>
    );
  }

  const selected = everyone.filter(
    (s) =>
      (filter.ageBand === ANY || s.ageBand === filter.ageBand) &&
      (filter.gender === ANY || s.gender === filter.gender) &&
      (filter.country === ANY || s.country === filter.country),
  );
  const people = headcount(selected);
  const countries = rankedBars(selected, "country");
  const isFiltered = Object.values(filter).some((value) => value !== ANY);

  return (
    <>
      {header}
      <div className="mb-3 flex flex-wrap gap-2">
        <Filter
          label="Age"
          any="All ages"
          value={filter.ageBand}
          options={[...AGE_BANDS, NOT_GIVEN]}
          onChange={(ageBand) => setFilter({ ...filter, ageBand })}
        />
        <Filter
          label="Gender"
          any="All genders"
          value={filter.gender}
          options={[...GENDERS, NOT_GIVEN]}
          onChange={(gender) => setFilter({ ...filter, gender })}
        />
        <Filter
          label="Country"
          any="All countries"
          value={filter.country}
          options={rankedBars(everyone, "country").map((bar) => bar.label)}
          onChange={(country) => setFilter({ ...filter, country })}
        />
        {isFiltered && (
          <Button variant="ghost" onClick={() => setFilter(noFilter)}>
            Clear filters
          </Button>
        )}
      </div>
      <div className="grid grid-cols-2 gap-3 lg:grid-cols-4">
        <StatTile
          label={isFiltered ? "Matching people" : "Profiles"}
          value={people.toLocaleString("en")}
          hint={isFiltered ? `of ${profiles.toLocaleString("en")} profiles` : "filled in so far"}
        />
        <StatTile
          label="Completion"
          value={`${Math.round((profiles / accounts) * 100)}%`}
          hint={`of all ${accounts.toLocaleString("en")} sign-ups`}
        />
        <StatTile label="Median age" value={medianAge(selected)?.toString() ?? "–"} hint="of those who gave a year" />
        <StatTile
          label="Countries"
          value={countries.filter((bar) => !bar.unknown).length.toString()}
          hint="people are coming from"
        />
      </div>
      {people === 0 ? (
        <Card className="mt-3">
          <EmptyState icon={SearchX} title="Nobody matches" description="No profile fits all of these filters." />
        </Card>
      ) : (
        <div className="mt-3 grid items-start gap-3 lg:grid-cols-2">
          <Card className="lg:col-span-2">
            <CardHeader>
              <CardTitle>Age</CardTitle>
              <CardDescription>People by the age they turn this year.</CardDescription>
            </CardHeader>
            <CardContent>
              <ColumnChart bars={ageBars(selected)} total={people} />
            </CardContent>
          </Card>
          <Card>
            <CardHeader>
              <CardTitle>Country</CardTitle>
              <CardDescription>Where people travel from.</CardDescription>
            </CardHeader>
            <CardContent>
              <BarList bars={countries} total={people} limit={8} />
            </CardContent>
          </Card>
          <Card>
            <CardHeader>
              <CardTitle>Gender</CardTitle>
              <CardDescription>As given in the profile.</CardDescription>
            </CardHeader>
            <CardContent>
              <BarList bars={rankedBars(selected, "gender")} total={people} />
            </CardContent>
          </Card>
        </div>
      )}
    </>
  );
}
