import { useMemo } from "react";
import { useNavigate } from "react-router";
import { PlaceKind } from "@evd/sdk";
import { BarList, ColumnChart, VersusLegend, type Bar } from "@/components/charts";
import { ChartCard, Findings } from "@/components/insight-charts";
import type { Slice } from "@/components/insights/slice";
import { AGE_BANDS, NOT_GIVEN } from "@/lib/audience";
import { differences, standouts, traitsOf, type Finding } from "@/lib/findings";
import { formatPercent } from "@/lib/format";
import { EVERYONE, average, groupBy, itemNames, shareOf, timeShareAt, type Activity, type Dimension } from "@/lib/insights";

function SectionTitle({ title, description }: { title: string; description: string }) {
  return (
    <header className="mt-10 mb-4 first:mt-0">
      <h3 className="text-xl font-extrabold tracking-tight [font-stretch:120%]">{title}</h3>
      <p className="mt-1 text-sm text-muted-foreground">{description}</p>
    </header>
  );
}

const peopleNote = (count: number) => (count === 1 ? "1 person" : `${count.toLocaleString("en")} people`);

const highestFirst = (bars: Bar[]) => bars.sort((a, b) => b.value - a.value || a.label.localeCompare(b.label));

/** Which part of them has each value. */
function segmentBars(people: Activity[], others: Activity[] | undefined, dimension: Dimension): Bar[] {
  const [mine, theirs] = [groupBy(people, dimension), others && groupBy(others, dimension)];
  const bars = [...mine].map(([label, members]) => ({
    label,
    value: members.length / people.length,
    other: theirs && (theirs.get(label)?.length ?? 0) / Math.max(1, others?.length ?? 0),
    note: peopleNote(members.length),
    unknown: label === NOT_GIVEN,
  }));
  return bars.sort((a, b) => Number(a.unknown) - Number(b.unknown) || b.value - a.value);
}

/** Everything about the people that were picked: what sets them apart, what they like, and who they are. */
export function Profile({ insights, people, audience, others, who, versus, toggle, change }: Slice) {
  const navigate = useNavigate();
  const { places, merchants } = insights;
  const traits = useMemo(() => traitsOf(places, itemNames(insights)), [insights, places]);
  const apart = useMemo(
    () => (others ? differences({ label: who, audience: EVERYONE, people }, others, traits) : undefined),
    [people, others, traits, who],
  );
  const within = useMemo(() => standouts(people, traits), [people, traits]);

  const placeBars = (kinds: PlaceKind[]) =>
    highestFirst(
      places
        .filter(({ kind }) => kinds.includes(kind))
        .map(({ id, name }) => {
          const at = (activity: Activity) => timeShareAt(activity, id);
          return {
            id,
            label: name,
            value: average(people, at),
            other: others && average(others, at),
            note: `${formatPercent(shareOf(people, ({ msAt }) => msAt.has(id)))} of them went there`,
          };
        }),
    );
  const shareBars = (entries: { id?: number; label: string; has: (activity: Activity) => boolean }[]) =>
    highestFirst(
      entries.filter(({ has }) => people.some(has) || others?.some(has)).map(({ id, label, has }) => ({
        id,
        label,
        value: shareOf(people, has),
        other: others && shareOf(others, has),
        note: peopleNote(people.filter(has).length),
      })),
    );
  const ages = segmentBars(people, others, "age");
  const compared = others && <div className="mt-4"><VersusLegend who={who} versus={versus} /></div>;
  const percents = { format: formatPercent, versus };
  const pickPlace = ({ id }: Bar) => toggle("place", String(id));

  const charts = [
    audience.age.length !== 1 && (
      <ChartCard key="age" title="Age" description="The age they turn this year.">
        <ColumnChart
          bars={[...AGE_BANDS, NOT_GIVEN].flatMap((band) => ages.find(({ label }) => label === band) ?? (band === NOT_GIVEN ? [] : [{ label: band, value: 0 }]))}
          {...percents}
          onPick={({ label }) => toggle("age", label)}
        />
        {compared}
      </ChartCard>
    ),
    audience.gender.length !== 1 && (
      <ChartCard key="gender" title="Gender" description="As given in the profile.">
        <BarList bars={segmentBars(people, others, "gender")} {...percents} onPick={({ label }) => toggle("gender", label)} />
        {compared}
      </ChartCard>
    ),
    audience.country.length !== 1 && (
      <ChartCard key="country" title="Country" description="Where they travel from.">
        <BarList bars={segmentBars(people, others, "country")} {...percents} limit={8} onPick={({ label }) => toggle("country", label)} />
        {compared}
      </ChartCard>
    ),
  ].filter(Boolean);

  const open = ({ crew, trait }: Finding) =>
    change({ audience: { ...EVERYONE, ...crew.audience }, tab: trait.about === "item" ? "purchases" : trait.about === "place" ? "places" : "profile" });

  const likes = (
    <>
      <SectionTitle title={others ? "What they like" : "What people like"} description="Pick anything to narrow it down to the people who went there or bought it." />
      <div className="grid gap-3 lg:grid-cols-2">
        <ChartCard title="Stages" description="Which part of their time they spend at each.">
          <BarList bars={placeBars([PlaceKind.STAGE])} {...percents} onPick={pickPlace} />
          {compared}
        </ChartCard>
        <ChartCard title="Venues" description="Bars, food, shops and everywhere else they hang out, by time.">
          <BarList bars={placeBars([PlaceKind.BAR, PlaceKind.FOOD, PlaceKind.SHOP, PlaceKind.CAMPING, PlaceKind.UNSPECIFIED])} {...percents} limit={8} onPick={pickPlace} />
          {compared}
        </ChartCard>
        <ChartCard title="Shops and stands" description="How many of them bought something at each merchant. Pick one to see its products.">
          <BarList
            bars={shareBars(merchants.map(({ id, name }) => ({ id, label: name, has: ({ purchases }) => purchases.some(({ merchantId }) => merchantId === id) })))}
            {...percents}
            limit={8}
            onPick={({ id }) => navigate(`/payments/${id}`)}
          />
          {compared}
        </ChartCard>
        <ChartCard title="Products" description="How many of them bought each at least once.">
          <BarList
            bars={shareBars(itemNames(insights).map((name) => ({ label: name, has: ({ units }) => units.has(name) })))}
            {...percents}
            limit={8}
            onPick={({ label }) => toggle("item", label)}
          />
          {compared}
        </ChartCard>
      </div>
    </>
  );

  return (
    <>
      {apart && (
        <>
          {apart.sure.length > 0 && (
            <>
              <SectionTitle title="What sets them apart" description={`The differences from ${versus} that are too big to be a coincidence, the surest first.`} />
              <Findings findings={apart.sure.slice(0, 9)} versus={versus} />
            </>
          )}
          {apart.weak.length > 0 && apart.sure.length < 6 && (
            <>
              <SectionTitle
                title={apart.sure.length > 0 ? "What might set them apart too" : "What might set them apart"}
                description="Weaker signs. With this many things compared, one or two of these can be a coincidence."
              />
              <Findings findings={apart.weak.slice(0, 6)} versus={versus} />
            </>
          )}
          {apart.sure.length + apart.weak.length === 0 && (
            <p className="text-sm text-muted-foreground">They don't clearly differ from {versus} in what they do or buy.</p>
          )}
          {likes}
        </>
      )}
      {within.length > 0 && (
        <>
          <SectionTitle
            title={others ? "Differences among them" : "What stands out"}
            description={`Found by comparing ${others ? "their" : "all"} ages, genders, countries and groups on everything they do. Pick one to look closer.`}
          />
          <Findings findings={within.slice(0, others ? 6 : 9)} versus="the rest" onPick={open} />
        </>
      )}
      {charts.length > 0 && (
        <>
          <SectionTitle title={others ? "Who else they are" : "Who they are"} description="Pick an age, gender or country to see everything about those people." />
          <div className="grid grid-cols-[repeat(auto-fit,minmax(20rem,1fr))] gap-3">{charts}</div>
        </>
      )}
      {!others && likes}
    </>
  );
}
