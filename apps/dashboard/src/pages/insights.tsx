import { useCallback, useMemo } from "react";
import { Footprints, SearchX, TriangleAlert, X } from "lucide-react";
import { EmptyState } from "@/components/empty-state";
import { AudiencePicker } from "@/components/insights/audience-picker";
import { Behavior } from "@/components/insights/behavior";
import { Groups } from "@/components/insights/groups";
import { People } from "@/components/insights/people";
import { Places } from "@/components/insights/places";
import { Profile } from "@/components/insights/profile";
import { Purchases } from "@/components/insights/purchases";
import type { Slice } from "@/components/insights/slice";
import { PageHeader } from "@/components/layout";
import { FiltersSkeleton } from "@/components/skeletons";
import { Stat, Stats } from "@/components/stats";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";
import { Select } from "@/components/ui/select";
import { Loading, Skeleton } from "@/components/ui/skeleton";
import { formatCents, formatDay, formatPercent } from "@/lib/format";
import { DAY_PARTS, EVERYONE, activitiesIn, average, fits, isEveryone, loadInsights, shareOf, type Activity } from "@/lib/insights";
import { TABS, describe, useInsightsView, type Tab } from "@/lib/insights-view";
import { placeNamer } from "@/lib/places";
import { useApi } from "@/lib/use-api";
import { cn } from "@/lib/utils";

const header = <PageHeader title="Insights" description="What people do, like and buy. Pick who to look at, or pick anything in a chart to go deeper." />;

const startUpper = (text: string) => text.charAt(0).toUpperCase() + text.slice(1);

const FIGURES: { label: string; of: (people: Activity[]) => string; hint: string }[] = [
  { label: "Time there", of: (people) => `${(average(people, ({ ms }) => ms) / 3_600_000).toFixed(1)} h`, hint: "per person" },
  { label: "Places", of: (people) => average(people, ({ msAt }) => msAt.size).toFixed(1), hint: "per person" },
  { label: "Spent", of: (people) => formatCents(average(people, ({ cents }) => cents)), hint: "per person" },
  { label: "Buyers", of: (people) => formatPercent(shareOf(people, ({ cents }) => cents > 0)), hint: "paid at least once" },
  { label: "In a group", of: (people) => formatPercent(shareOf(people, ({ groups }) => groups.length > 0)), hint: "with friends from the app" },
];

function TabBody({ tab, slice }: { tab: Tab; slice: Slice }) {
  switch (tab) {
    case "profile":
      return <Profile {...slice} />;
    case "places":
      return <Places {...slice} />;
    case "purchases":
      return <Purchases {...slice} />;
    case "behavior":
      return <Behavior {...slice} />;
    case "groups":
      return <Groups {...slice} />;
    case "people":
      return <People {...slice} />;
  }
}

export function Insights() {
  const loaded = useApi(loadInsights);
  const { view, change, toggle } = useInsightsView();
  const { tab, time, audience, versus } = view;
  const insights = loaded.status === "ready" ? loaded.data : undefined;

  const places = insights?.places;
  const placeName = useMemo(() => placeNamer(places ?? []), [places]);
  const day = time.day?.getTime();
  const everyone = useMemo(
    () => (insights ? activitiesIn(insights, { day: day === undefined ? undefined : new Date(day), part: time.part }) : []),
    [insights, day, time.part],
  );
  const people = useMemo(() => everyone.filter((activity) => fits(audience, activity)), [everyone, audience]);
  const others = useMemo(() => {
    if (versus) return everyone.filter((activity) => fits(versus, activity));
    return isEveryone(audience) ? undefined : everyone.filter((activity) => !fits(audience, activity));
  }, [everyone, audience, versus]);
  const pick = useCallback<Slice["toggle"]>(
    (dimension, value) => {
      toggle(dimension, value);
      document.querySelector("main")?.scrollTo({ top: 0, behavior: "smooth" });
    },
    [toggle],
  );
  const open = useCallback<Slice["change"]>(
    (changes) => {
      change(changes);
      document.querySelector("main")?.scrollTo({ top: 0, behavior: "smooth" });
    },
    [change],
  );

  if (loaded.status === "error") {
    return (
      <>
        {header}
        <Card>
          <EmptyState icon={TriangleAlert} title="Couldn't load insights" description="The API didn't answer. This page tries again every 30 seconds." />
        </Card>
      </>
    );
  }
  if (!insights) {
    return (
      <>
        {header}
        <Loading>
          <div className="mb-8 flex gap-2">
            <FiltersSkeleton />
            <FiltersSkeleton />
          </div>
          <Skeleton className="mb-8 h-20" />
          <div className="grid gap-3 lg:grid-cols-3">
            {Array.from({ length: 6 }, (_, i) => (
              <Skeleton key={i} className="h-40 rounded-xl" />
            ))}
          </div>
        </Loading>
      </>
    );
  }
  if (insights.days.length === 0) {
    return (
      <>
        {header}
        <Card>
          <EmptyState icon={Footprints} title="Nothing to learn from yet" description="Insights appear once people with a paired bracelet walk around and pay." />
        </Card>
      </>
    );
  }

  const isFiltered = !isEveryone(audience);
  const who = isFiltered ? startUpper(describe(audience, placeName)) : "Everyone";
  const versusWho = !versus ? "everyone else" : isEveryone(versus) ? "everyone" : describe(versus, placeName);
  const slice: Slice = { insights, everyone, people, audience, others, who, versus: versusWho, placeName, toggle: pick, change: open };

  return (
    <>
      {header}
      <div className="sticky -top-8 z-30 -mx-(--gutter) -mt-3 mb-6 border-b bg-background px-(--gutter) py-3">
        <div className="flex flex-wrap items-center gap-2">
          <Select
            aria-label="Day"
            value={day ?? ""}
            onChange={(e) => change({ time: { ...time, day: e.target.value ? new Date(Number(e.target.value)) : undefined } })}
          >
            <option value="">All days</option>
            {insights.days.map((each) => (
              <option key={each.getTime()} value={each.getTime()}>
                {formatDay(each)}
              </option>
            ))}
          </Select>
          <Select aria-label="Time of day" value={time.part ?? ""} onChange={(e) => change({ time: { ...time, part: e.target.value || undefined } })}>
            <option value="">All hours</option>
            {DAY_PARTS.map(({ key, label }) => (
              <option key={key} value={key}>
                {label}
              </option>
            ))}
          </Select>
          <span aria-hidden className="mx-1 h-6 w-px bg-border" />
          <AudiencePicker everyone={everyone} audience={audience} placeName={placeName} onChange={(audience) => change({ audience })} />
          {isFiltered && (
            <Button variant="ghost" onClick={() => change({ audience: EVERYONE, versus: null })}>
              Clear
            </Button>
          )}
          {!versus && (
            <Button variant="outline" className="ml-auto" onClick={() => change({ versus: EVERYONE })}>
              Compare
            </Button>
          )}
        </div>
        {versus && (
          <div className="mt-2 flex flex-wrap items-center gap-2">
            <span className="mr-1 text-sm text-muted-foreground">compared with</span>
            <AudiencePicker everyone={everyone} audience={versus} placeName={placeName} onChange={(versus) => change({ versus })} />
            <Button variant="ghost" size="icon" aria-label="Stop comparing" title="Stop comparing" onClick={() => change({ versus: null })}>
              <X aria-hidden />
            </Button>
          </div>
        )}
      </div>

      <h2 className="mb-5 max-w-4xl text-2xl font-extrabold tracking-tight text-balance [font-stretch:120%]">
        {who}
        {others && <span className="font-medium text-muted-foreground [font-stretch:100%]"> compared with {versusWho}</span>}
      </h2>
      {people.length === 0 ? (
        <Card>
          <EmptyState icon={SearchX} title="Nobody matches" description="No one with a bracelet fits all of this. Take something out again." />
        </Card>
      ) : (
        <>
          <Stats className="grid-cols-6">
            <Stat
              label="People"
              value={people.length.toLocaleString("en")}
              hint={others ? `${others.length.toLocaleString("en")} for ${versus ? "the others" : versusWho}` : "with a bracelet"}
            />
            {FIGURES.map(({ label, of, hint }) => (
              <Stat key={label} label={label} value={of(people)} hint={others && others.length > 0 ? `${hint}, ${of(others)} for the others` : hint} />
            ))}
          </Stats>
          <div role="tablist" aria-label="Insights" className="mb-6 flex gap-1 border-b">
            {TABS.map(({ value, label }) => (
              <button
                key={value}
                type="button"
                role="tab"
                aria-selected={tab === value}
                className={cn(
                  "-mb-px border-b-2 border-transparent px-3 pb-2.5 text-sm text-muted-foreground outline-none transition-colors hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring",
                  tab === value && "border-primary font-medium text-foreground",
                )}
                onClick={() => change({ tab: value })}
              >
                {label}
              </button>
            ))}
          </div>
          <div role="tabpanel" key={tab} className="animate-in fade-in duration-200">
            <TabBody tab={tab} slice={slice} />
          </div>
        </>
      )}
    </>
  );
}
