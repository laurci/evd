import { useState } from "react";
import { ChartColumn, SearchX, TriangleAlert } from "lucide-react";
import { BarList, ColumnChart } from "@/components/charts";
import { DemographicFilters, isFiltered, matches, noFilter } from "@/components/demographic-filters";
import { EmptyState } from "@/components/empty-state";
import { PageHeader } from "@/components/layout";
import { StatTile } from "@/components/stat-tile";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { api } from "@/lib/api";
import { ageBars, headcount, medianAge, rankedBars, toSegment } from "@/lib/audience";
import { useApi } from "@/lib/use-api";

const loadAudience = () => api.attendees.audience({});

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
  const everyone = cohorts.map(({ demographics, attendees }) => toSegment(demographics, attendees, year));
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

  const selected = everyone.filter((segment) => matches(filter, segment));
  const people = headcount(selected);
  const countries = rankedBars(selected, "country");
  const filtered = isFiltered(filter);

  return (
    <>
      {header}
      <DemographicFilters
        filter={filter}
        countries={rankedBars(everyone, "country").map((bar) => bar.label)}
        onChange={setFilter}
      />
      <div className="grid grid-cols-2 gap-3 lg:grid-cols-4">
        <StatTile
          label={filtered ? "Matching people" : "Profiles"}
          value={people.toLocaleString("en")}
          hint={filtered ? `of ${profiles.toLocaleString("en")} profiles` : "filled in so far"}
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
