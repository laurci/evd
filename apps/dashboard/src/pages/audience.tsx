import { useState } from "react";
import { ChartColumn, SearchX, TriangleAlert } from "lucide-react";
import { useNavigate } from "react-router";
import { Subject } from "@evd/sdk";
import { BarList, ColumnChart } from "@/components/charts";
import { DemographicFilters, isFiltered, matches, noFilter } from "@/components/demographic-filters";
import { EmptyState } from "@/components/empty-state";
import { PageHeader } from "@/components/layout";
import { BarListSkeleton, ColumnChartSkeleton, FiltersSkeleton, StatsSkeleton } from "@/components/skeletons";
import { Stat, Stats } from "@/components/stats";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { Loading, Skeleton } from "@/components/ui/skeleton";
import type { Crowd } from "@/lib/api";
import { ageBars, headcount, medianAge, rankedBars, toSegment } from "@/lib/audience";
import type { Audience as Picked } from "@/lib/insights";
import { insightsUrl } from "@/lib/insights-view";
import { useApi } from "@/lib/use-api";

const loadAudience = ({ api, festivalId }: Crowd) => api.attendees.audience({ festivalId });

function AudienceSkeleton() {
  return (
    <>
      <Loading className="mb-8 flex gap-2">
        <FiltersSkeleton />
      </Loading>
      <StatsSkeleton labels={["Profiles", "Completion", "Median age", "Countries"]} />
      <div className="grid items-start gap-3 lg:grid-cols-2">
        {[<ColumnChartSkeleton />, <BarListSkeleton />, <BarListSkeleton rows={4} />].map((chart, i) => (
          <Card key={i} className={i === 0 ? "lg:col-span-2" : undefined}>
            <CardHeader>
              <Skeleton className="h-3.5 w-16" />
              <Skeleton className="h-3 w-44" />
            </CardHeader>
            <CardContent>{chart}</CardContent>
          </Card>
        ))}
      </div>
    </>
  );
}

export function Audience() {
  const audience = useApi(loadAudience, Subject.ATTENDEES);
  const [filter, setFilter] = useState(noFilter);
  const navigate = useNavigate();

  const header = <PageHeader title="Audience" description="Who's coming, from the profiles people fill in when they sign up. Pick an age, country or gender to see what those people like, do and buy." />;

  if (audience.status !== "ready") {
    return (
      <>
        {header}
        {audience.status === "error" ? (
          <Card>
            <EmptyState
              icon={TriangleAlert}
              title="Couldn't load the audience"
              description="The API didn't answer. This page tries again every 30 seconds."
            />
          </Card>
        ) : (
          <AudienceSkeleton />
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
  const open = (picked: Partial<Picked>) => {
    const { ageBand, gender, country } = filter;
    const chosen = { age: ageBand ? [ageBand] : [], gender: gender ? [gender] : [], country: country ? [country] : [] };
    void navigate(insightsUrl({ ...chosen, ...picked }));
  };

  return (
    <>
      {header}
      <div className="mb-8 flex flex-wrap gap-2">
        <DemographicFilters
          filter={filter}
          countries={rankedBars(everyone, "country").map((bar) => bar.label)}
          onChange={setFilter}
        />
      </div>
      <Stats>
        <Stat
          label={filtered ? "Matching people" : "Profiles"}
          value={people.toLocaleString("en")}
          hint={filtered ? `of ${profiles.toLocaleString("en")} profiles` : "filled in so far"}
        />
        <Stat
          label="Completion"
          value={`${Math.round((profiles / accounts) * 100)}%`}
          hint={`of all ${accounts.toLocaleString("en")} sign-ups`}
        />
        <Stat label="Median age" value={medianAge(selected)?.toString() ?? "–"} hint="of those who gave a year" />
        <Stat
          label="Countries"
          value={countries.filter((bar) => !bar.unknown).length.toString()}
          hint="people are coming from"
        />
      </Stats>
      {people === 0 ? (
        <Card>
          <EmptyState icon={SearchX} title="Nobody matches" description="No profile fits all of these filters." />
        </Card>
      ) : (
        <div className="grid items-start gap-3 lg:grid-cols-2">
          <Card className="lg:col-span-2">
            <CardHeader>
              <CardTitle>Age</CardTitle>
              <CardDescription>People by the age they turn this year.</CardDescription>
            </CardHeader>
            <CardContent>
              <ColumnChart bars={ageBars(selected)} total={people} onPick={({ label }) => open({ age: [label] })} />
            </CardContent>
          </Card>
          <Card>
            <CardHeader>
              <CardTitle>Country</CardTitle>
              <CardDescription>Where people travel from.</CardDescription>
            </CardHeader>
            <CardContent>
              <BarList bars={countries} total={people} limit={8} onPick={({ label }) => open({ country: [label] })} />
            </CardContent>
          </Card>
          <Card>
            <CardHeader>
              <CardTitle>Gender</CardTitle>
              <CardDescription>As given in the profile.</CardDescription>
            </CardHeader>
            <CardContent>
              <BarList bars={rankedBars(selected, "gender")} total={people} onPick={({ label }) => open({ gender: [label] })} />
            </CardContent>
          </Card>
        </div>
      )}
    </>
  );
}
