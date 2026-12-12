import { useMemo, type ReactNode } from "react";
import { ArrowRight, CircleSlash, Footprints, MapPinOff, TriangleAlert } from "lucide-react";
import { Link, useNavigate, useParams, useSearchParams } from "react-router";
import { Subject, type Place as Spot } from "@evd/sdk";
import { BarList, ColumnChart, VersusLegend, type Bar } from "@/components/charts";
import { EmptyState } from "@/components/empty-state";
import { ChartCard, Findings, SectionTitle, TopPeople } from "@/components/insight-charts";
import { BackLink, PageHeader } from "@/components/layout";
import { FlowLegend, MapView, SceneSkeleton } from "@/components/map-view";
import { Stat, Stats } from "@/components/stats";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";
import { Select } from "@/components/ui/select";
import { Loading, Skeleton } from "@/components/ui/skeleton";
import { AGE_BANDS, NOT_GIVEN } from "@/lib/audience";
import { useLiveEvents } from "@/lib/events";
import { useFestivalMap } from "@/lib/festival-map";
import { goesTo, isNeeded, keenest } from "@/lib/findings";
import { formatCents, formatClock, formatCount, formatDay, formatDuration, formatPercent } from "@/lib/format";
import { dayAfter } from "@/lib/history";
import {
  HOURS,
  MIN_PEOPLE,
  activitiesIn,
  average,
  groupBy,
  hourLabel,
  loadInsights,
  peopleByHour,
  ranked,
  shareOf,
  spendingByHour,
  sum,
  tally,
  timeShareAt,
  type Activity,
  type Dimension,
  type Insights,
} from "@/lib/insights";
import { dayKey, insightsUrl, placeUrl } from "@/lib/insights-view";
import { useLocatedBracelets } from "@/lib/locations";
import { kindLabel } from "@/lib/places";
import { toRoutes, type Route } from "@/lib/routes";
import { loadSchedule, type Act } from "@/lib/schedule";
import { useApi } from "@/lib/use-api";

const backLink = <BackLink to="/">Overview</BackLink>;

const STATS = ["Here now", "Visitors", "Time here", "Visits", "Busiest hour"];

/** How much of their time the people with each value spend here, next to everyone. */
function timeBars(everyone: Activity[], dimension: Dimension, place: number): Bar[] {
  const at = (activity: Activity) => timeShareAt(activity, place);
  const usual = average(everyone, at);
  return [...groupBy(everyone, dimension)]
    .filter(([, group]) => group.length >= MIN_PEOPLE)
    .map(([label, group]) => ({
      label,
      value: average(group, at),
      other: usual,
      unknown: label === NOT_GIVEN,
      note: `${formatCount(group.filter(({ msAt }) => msAt.has(place)).length)} of ${formatCount(group.length)} people came`,
    }))
    .sort((a, b) => Number(a.unknown) - Number(b.unknown) || b.value - a.value);
}

/** Who prefers this place to the others. */
function Fans({ place, everyone }: { place: Spot; everyone: Activity[] }) {
  const navigate = useNavigate();
  const keen = useMemo(() => keenest(everyone, goesTo(place)), [everyone, place]);
  const here = [String(place.id)];
  const bars = (dimension: Dimension) => timeBars(everyone, dimension, place.id);
  const ages = bars("age").sort((a, b) => [...AGE_BANDS, NOT_GIVEN].indexOf(a.label) - [...AGE_BANDS, NOT_GIVEN].indexOf(b.label));
  const shares = { format: formatPercent, versus: "for everyone" };
  const lookAt = (dimension: Dimension) => (bar: Bar) => navigate(insightsUrl({ [dimension]: [bar.label], place: here }));
  const legend = (
    <div className="mt-4">
      <VersusLegend who="Part of their time spent here" versus="Everyone" />
    </div>
  );
  return (
    <>
      <SectionTitle title={`Who likes ${place.name}`} description="Which part of their time people spend here, compared with everyone. Pick any of them to see what else they do.">
        <Button asChild variant="outline">
          <Link to={insightsUrl({ place: here }, "people")}>
            Look at its visitors <ArrowRight aria-hidden />
          </Link>
        </Button>
      </SectionTitle>
      {keen.length > 0 ? (
        <Findings findings={keen.slice(0, 6)} versus="everyone else" onPick={({ crew }) => navigate(insightsUrl({ ...crew.audience, place: here }))} />
      ) : (
        <p className="rounded-xl border bg-card p-5 text-sm text-muted-foreground">
          No age, gender or country clearly prefers it. With more visitors, small differences start to show.
        </p>
      )}
      <div className="mt-3 grid gap-3 lg:grid-cols-3">
        <ChartCard title="By age" description="The age they turn this year.">
          <ColumnChart bars={ages} onPick={lookAt("age")} {...shares} />
          {legend}
        </ChartCard>
        <ChartCard title="By gender" description="As given in the profile.">
          <BarList bars={bars("gender")} onPick={lookAt("gender")} {...shares} />
          {legend}
        </ChartCard>
        <ChartCard title="By country" description={`Countries with fewer than ${MIN_PEOPLE} people are left out.`}>
          <BarList bars={bars("country")} limit={8} onPick={lookAt("country")} {...shares} />
          {legend}
        </ChartCard>
      </div>
    </>
  );
}

/** Who was near a stage while each act played, biggest crowd first. */
function actBars(place: number, acts: Act[], visitors: Activity[]): Bar[] {
  return acts
    .map(({ id, artist, from, to }) => ({
      id,
      label: artist,
      value: visitors.filter(({ stays }) => stays.some((stay) => stay.placeId === place && stay.from < to && stay.to > from)).length,
      note: `${formatDay(from)}, ${formatClock(from)}–${formatClock(to)}`,
    }))
    .sort((a, b) => b.value - a.value);
}

/** What the merchants here sold. */
function Sales({ place, insights, people }: { place: Spot; insights: Insights; people: Activity[] }) {
  const navigate = useNavigate();
  const merchants = insights.merchants.filter(({ placeId }) => placeId === place.id);
  if (merchants.length === 0) return null;
  const customers = people.map((person) => ({
    ...person,
    purchases: person.purchases.filter(({ merchantId }) => merchants.some(({ id }) => id === merchantId)),
  }));
  const purchases = customers.flatMap(({ purchases }) => purchases);
  const revenue = sum(purchases.map(({ cents }) => cents));
  const units = tally(purchases.flatMap(({ lines }) => lines.map(({ name, quantity }) => [name, quantity])));
  const products = ranked(tally(purchases.flatMap(({ lines }) => lines.map(({ name, quantity, priceCents }) => [name, quantity * priceCents]))));
  const sellerOf = (product: string) => purchases.find(({ lines }) => lines.some(({ name }) => name === product))?.merchantId;
  return (
    <>
      <SectionTitle
        title="What people buy here"
        description={purchases.length === 0 ? "Nobody has paid here yet." : `${formatCents(revenue)} in ${purchases.length === 1 ? "1 payment" : `${formatCount(purchases.length)} payments`}.`}
      >
        <div className="flex flex-wrap gap-2">
          {merchants.map(({ id, name }) => (
            <Button key={id} asChild variant="outline">
              <Link to={`/payments/${id}`}>
                {name} <ArrowRight aria-hidden />
              </Link>
            </Button>
          ))}
        </div>
      </SectionTitle>
      {purchases.length > 0 && (
        <div className="grid gap-3 lg:grid-cols-2">
          <ChartCard title="Sales by hour" description="Revenue at each hour of the day.">
            <ColumnChart dense bars={spendingByHour(customers).map((cents, i) => ({ label: hourLabel(HOURS[i] ?? 0), value: cents }))} total={revenue} format={formatCents} />
          </ChartCard>
          <ChartCard title="Best sellers" description="The products that brought in the most. Pick one to see who buys it.">
            {products.length === 0 ? (
              <p className="text-sm text-muted-foreground">Everything was charged as an amount, without products.</p>
            ) : (
              <BarList
                bars={products.map(([name, cents]) => ({ label: name, value: cents, note: `${formatCount(units.get(name) ?? 0)} sold` }))}
                total={sum(products.map(([, cents]) => cents))}
                format={formatCents}
                limit={6}
                onPick={({ label }) => navigate(`/payments/${sellerOf(label)}?${new URLSearchParams({ product: label })}`)}
              />
            )}
          </ChartCard>
        </div>
      )}
    </>
  );
}

/** Where its visitors come from and go next. */
function Ways({ place, places, everyone }: { place: Spot; places: Spot[]; everyone: Activity[] }) {
  const navigate = useNavigate();
  const { state: map } = useFestivalMap();
  const routes = toRoutes(everyone.map(({ id, stays }) => ({ bracelet: id, placeIds: stays.map(({ placeId }) => placeId) })), places);
  const [arriving, leaving] = [routes.filter(({ to }) => to.id === place.id), routes.filter(({ from }) => from.id === place.id)];
  if (arriving.length + leaving.length === 0) return null;
  const card = (title: string, description: string, routes: Route[], end: "from" | "to"): ReactNode => (
    <ChartCard title={title} description={description}>
      <BarList
        bars={routes.map((route) => ({ id: route[end].id, label: route[end].name, value: route.trips }))}
        total={sum(routes.map(({ trips }) => trips))}
        limit={6}
        onPick={({ id }) => navigate(placeUrl(Number(id)))}
      />
    </ChartCard>
  );
  const trips = (id: number, routes: Route[], end: "from" | "to") => formatCount(sum(routes.filter((route) => route[end].id === id).map(({ trips }) => trips)));
  return (
    <>
      <SectionTitle title="Before and after" description="The places people go straight from and to, counted in trips. Pick one to see it." />
      <div className="grid items-start gap-3 xl:grid-cols-[minmax(0,1fr)_26rem]">
        <ChartCard title="On the map" description={`Every trip to and from ${place.name}.`}>
          {map.status === "loading" ? (
            <Loading>
              <SceneSkeleton around="24rem" />
            </Loading>
          ) : (
            <MapView
              around="24rem"
              map={map.status === "ready" ? map.data : null}
              pins={places.map((each) => ({
                ...each,
                detail:
                  each.id === place.id
                    ? "you're looking at it"
                    : `${trips(each.id, arriving, "from")} came from there, ${trips(each.id, leaving, "to")} went there next`,
              }))}
              layer={{ show: "flow", trips: [...arriving, ...leaving].map(({ from, to, trips }) => ({ from: from.id, to: to.id, trips })) }}
            >
              <FlowLegend />
            </MapView>
          )}
        </ChartCard>
        <div className="grid gap-3">
          {card("Where they come from", "The place they were at just before.", arriving, "from")}
          {card("Where they go next", "The place they go straight to from here.", leaving, "to")}
        </div>
      </div>
    </>
  );
}

function Profile({ place, insights }: { place: Spot; insights: Insights }) {
  const navigate = useNavigate();
  const [params, setParams] = useSearchParams();
  const { placeOnline } = useLiveEvents();
  const bracelets = useLocatedBracelets();
  const schedule = useApi(loadSchedule, Subject.SCHEDULE);
  const day = insights.days.find((day) => dayKey(day) === params.get("day"));
  const at = day?.getTime();
  const all = useMemo(() => activitiesIn(insights, { day: at === undefined ? undefined : new Date(at), part: undefined }), [insights, at]);
  const everyone = useMemo(() => all.filter(({ ms }) => ms > 0), [all]);

  const visitors = everyone.filter(({ msAt }) => msAt.has(place.id));
  const visits = sum(visitors.map(({ stays }) => stays.filter(({ placeId }) => placeId === place.id).length));
  const crowd = peopleByHour(everyone, everyone)(place.id);
  const peak = crowd.indexOf(Math.max(...crowd));
  const here = bracelets.status === "ready" ? bracelets.data.filter(({ placeId }) => placeId === place.id).length : undefined;
  const isOnline = placeOnline.get(place.id) ?? place.online;
  const now = new Date();
  const acts = (schedule.status === "ready" ? schedule.data : []).filter(
    ({ stageId, from, to }) => stageId === place.id && from < now && (!day || (from < dayAfter(day) && to > day)),
  );
  const onDay = day ? "that day" : "at the event";

  return (
    <>
      {backLink}
      <PageHeader title={place.name} description={kindLabel(place.kind)}>
        <div className="flex items-center gap-2">
          {!isOnline && (
            <span className="mr-2 flex items-center gap-1.5 text-sm text-muted-foreground">
              <CircleSlash aria-hidden className="size-3.5" /> Basestation offline
            </span>
          )}
          <Select aria-label="Day" value={day ? dayKey(day) : ""} onChange={(e) => setParams(e.target.value ? { day: e.target.value } : {}, { replace: true })}>
            <option value="">All days</option>
            {insights.days.map((each) => (
              <option key={dayKey(each)} value={dayKey(each)}>
                {formatDay(each)}
              </option>
            ))}
          </Select>
          <Select aria-label="Place" className="min-w-44" value={place.id} onChange={(e) => navigate({ pathname: placeUrl(Number(e.target.value)), search: params.toString() })}>
            {insights.places.map(({ id, name }) => (
              <option key={id} value={id}>
                {name}
              </option>
            ))}
          </Select>
        </div>
      </PageHeader>
      <Stats className="grid-cols-5">
        <Stat label="Here now" value={bracelets.status === "error" ? "–" : here?.toLocaleString("en")} hint={bracelets.status === "loading" ? undefined : "nearest to it right now"} />
        <Stat
          label="Visitors"
          value={formatCount(visitors.length)}
          hint={everyone.length === 0 ? "nobody has come yet" : `${formatPercent(visitors.length / everyone.length)} of everyone ${onDay}`}
        />
        <Stat
          label="Time here"
          value={visitors.length === 0 ? "–" : formatDuration(average(visitors, ({ msAt }) => msAt.get(place.id) ?? 0))}
          hint={`per visitor, ${formatPercent(average(everyone, (activity) => timeShareAt(activity, place.id)))} of everyone's time`}
        />
        <Stat
          label="Visits"
          value={visitors.length === 0 ? "–" : formatCount(visits / visitors.length)}
          hint={`per visitor, ${formatPercent(shareOf(visitors, ({ stays }) => stays.filter(({ placeId }) => placeId === place.id).length > 1))} came back`}
        />
        <Stat
          label="Busiest hour"
          value={visitors.length === 0 ? "–" : hourLabel(HOURS[peak] ?? 0)}
          hint={`about ${formatCount(Math.round(crowd[peak] ?? 0))} people${day ? "" : " on an average day"}`}
        />
      </Stats>
      {visitors.length === 0 ? (
        <Card>
          <EmptyState icon={Footprints} title={day ? "Nobody came this day" : "Nobody yet"} description="Who comes here, when and from where shows up once its basestation hears paired bracelets." />
        </Card>
      ) : (
        <>
          <div className="grid gap-3 lg:grid-cols-[3fr_2fr]">
            <ChartCard title="When it's busy" description={`How many people are here at each hour of ${day ? "this day" : "an average day"}.`}>
              <ColumnChart dense bars={crowd.map((people, i) => ({ label: hourLabel(HOURS[i] ?? 0), value: people }))} />
            </ChartCard>
            <ChartCard title="Who spends the most time here" description="Pick someone to see their whole festival.">
              <TopPeople people={visitors} of={({ msAt }) => msAt.get(place.id) ?? 0} format={formatDuration} limit={5} />
            </ChartCard>
          </div>
          {acts.length > 0 && (
            <ChartCard title="Who drew the biggest crowd" description="How many people were at the stage while each act played." className="mt-3">
              <BarList bars={actBars(place.id, acts, visitors)} limit={8} />
            </ChartCard>
          )}
          <Sales place={place} insights={insights} people={all} />
          {!isNeeded(place) && <Fans place={place} everyone={everyone} />}
          <Ways place={place} places={insights.places} everyone={everyone} />
        </>
      )}
    </>
  );
}

/** Everything about one place on the map: who comes, when, where they come from, and what they buy. */
export function Place() {
  const { id } = useParams();
  const insights = useApi(loadInsights, Subject.PLACES);

  if (insights.status === "loading") {
    return (
      <>
        {backLink}
        <Loading className="mb-8 h-9">{null}</Loading>
        <Stats className="grid-cols-5">
          {STATS.map((label) => (
            <Stat key={label} label={label} value={undefined} hint={undefined} />
          ))}
        </Stats>
        <Loading className="grid gap-3 lg:grid-cols-[3fr_2fr]">
          <Skeleton className="h-72 rounded-xl" />
          <Skeleton className="h-72 rounded-xl" />
        </Loading>
      </>
    );
  }
  const place = insights.status === "ready" ? insights.data.places.find((place) => String(place.id) === id) : undefined;
  if (insights.status === "ready" && place) return <Profile place={place} insights={insights.data} />;
  return (
    <>
      {backLink}
      <Card>
        {insights.status === "error" ? (
          <EmptyState icon={TriangleAlert} title="Couldn't load this place" description="The API didn't answer. This page tries again every 30 seconds." />
        ) : (
          <EmptyState icon={MapPinOff} title="No such place" description="It isn't on this event's map, or no longer exists." />
        )}
      </Card>
    </>
  );
}
