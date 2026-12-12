import { useState } from "react";
import { useNavigate } from "react-router";
import { ShoppingBasket } from "lucide-react";
import { BarList, ColumnChart, VersusLegend, type Bar } from "@/components/charts";
import { EmptyState } from "@/components/empty-state";
import { ChartCard, Choice } from "@/components/insight-charts";
import { SegmentGrid } from "@/components/insights/segment-grid";
import type { Slice } from "@/components/insights/slice";
import { Card } from "@/components/ui/card";
import { buys } from "@/lib/findings";
import { formatCents, formatCount, formatPercent } from "@/lib/format";
import { histogram } from "@/lib/histogram";
import { HOURS, average, boughtTogether, hourLabel, itemNames, shareOf, spendingByHour, sum, type Activity } from "@/lib/insights";

const MEASURES = [
  { value: "buyers", label: "Who bought it", description: "How many of them bought each product at least once.", format: formatPercent },
  { value: "units", label: "Units", description: "How many of each an average one of them bought.", format: (units: number) => units.toLocaleString("en", { maximumFractionDigits: 2 }) },
  { value: "money", label: "Money", description: "How much an average one of them spent on each product.", format: formatCents },
] as const;

type Measure = (typeof MEASURES)[number]["value"];

function measure(people: Activity[], item: string, by: Measure): number {
  switch (by) {
    case "buyers":
      return shareOf(people, ({ units }) => units.has(item));
    case "units":
      return average(people, ({ units }) => units.get(item) ?? 0);
    case "money":
      return average(people, ({ centsOn }) => centsOn.get(item) ?? 0);
  }
}

/** More columns than this don't fit next to each other. */
const MOST_COLUMNS = 12;

const byHour = (people: Activity[]) => {
  const cents = spendingByHour(people);
  const total = sum(cents) || 1;
  return cents.map((each) => each / total);
};

/** What these people buy, together with what, where, when and for how much. */
export function Purchases({ insights, people, audience, others, who, versus, toggle }: Slice) {
  const navigate = useNavigate();
  const [by, setBy] = useState<Measure>("buyers");
  const { description, format } = MEASURES.find(({ value }) => value === by)!;
  const compared = others && <div className="mt-4"><VersusLegend who={who} versus={versus} /></div>;

  if (people.every(({ cents }) => cents === 0)) {
    return (
      <Card>
        <EmptyState icon={ShoppingBasket} title="They haven't bought anything" description="Products show up here once one of them pays at a merchant." />
      </Card>
    );
  }

  const items = itemNames(insights)
    .map((item) => ({ item, buyers: measure(people, item, "buyers") }))
    .filter(({ buyers }) => buyers > 0)
    .sort((a, b) => b.buyers - a.buyers);
  const bars = items
    .map(({ item, buyers }): Bar => ({
      label: item,
      value: measure(people, item, by),
      other: others && measure(others, item, by),
      note: `${formatCount(Math.round(buyers * people.length))} of them bought it`,
    }))
    .sort((a, b) => b.value - a.value);
  const inBaskets = sum(people.flatMap(({ centsOn }) => [...centsOn.values()]));
  const withoutItems = sum(people.map(({ cents }) => cents)) - inBaskets;

  const merchants = insights.merchants.flatMap(({ id, name, placeId }) => {
    const passed = ({ msAt, purchases }: Activity) => msAt.has(placeId) || purchases.some(({ merchantId }) => merchantId === id);
    const paid = ({ purchases }: Activity) => purchases.some(({ merchantId }) => merchantId === id);
    const visitors = people.filter(passed);
    if (placeId === 0 || visitors.length === 0) return [];
    const buyers = visitors.filter(paid).length;
    return [{
      id,
      label: name,
      value: buyers / visitors.length,
      other: others && shareOf(others.filter(passed), paid),
      note: `${formatCount(buyers)} of the ${formatCount(visitors.length)} who came by`,
    }];
  });
  const pairs = boughtTogether(people).filter(({ lift }) => lift > 1.1).slice(0, 8);
  const [mine, theirs] = [byHour(people), others && byHour(others)];

  return (
    <div className="grid gap-3 lg:grid-cols-2">
      <ChartCard title="Products" description={description} tools={<Choice label="Measure" options={MEASURES} value={by} onChange={setBy} />}>
        <BarList bars={bars} format={format} versus={versus} limit={12} onPick={({ label }) => toggle("item", label)} />
        {compared}
        {withoutItems > 0 && (
          <p className="mt-3 text-xs text-muted-foreground">
            {formatCents(withoutItems)} more was charged as an amount, without saying what for.
          </p>
        )}
      </ChartCard>
      <div className="grid gap-3">
        <ChartCard title="From coming by to buying" description="Out of everyone who came to a merchant's place, how many paid there. Pick one to see its products.">
          <BarList bars={merchants.sort((a, b) => b.value - a.value)} format={formatPercent} versus={versus} limit={8} onPick={({ id }) => navigate(`/payments/${id}`)} />
          {compared}
        </ChartCard>
        <ChartCard title="Often bought by the same people" description="Compared with how often it would happen if one had nothing to do with the other.">
          {pairs.length === 0 ? (
            <p className="text-sm text-muted-foreground">Nothing stands out yet.</p>
          ) : (
            <ul className="divide-y text-sm">
              {pairs.map(({ items: [a, b], people: both, lift }) => (
                <li key={`${a} ${b}`} className="flex items-baseline gap-4 py-2">
                  <span className="mr-auto">
                    {a} <span className="text-muted-foreground">and</span> {b}
                  </span>
                  <span className="text-muted-foreground tabular-nums">{both.toLocaleString("en")} people</span>
                  <span className="w-12 text-right font-semibold tabular-nums">{lift.toFixed(1)}×</span>
                </li>
              ))}
            </ul>
          )}
        </ChartCard>
      </div>
      <SegmentGrid
        title="Who prefers which product"
        description="How many of each segment bought it, against the average."
        people={people}
        audience={audience}
        columns={items.slice(0, MOST_COLUMNS).map(({ item }) => ({ key: item, label: item, trait: buys(item) }))}
        onPick={toggle}
      />
      <ChartCard title="How much they spend" description="How many of them spent this much in total.">
        <ColumnChart
          dense
          bars={histogram(people.map(({ cents }) => cents / 100), others?.map(({ cents }) => cents / 100), "0")}
          format={formatPercent}
          versus={versus}
        />
        {compared}
      </ChartCard>
      <ChartCard title="When they buy" description="Which part of their money goes in each hour of the day.">
        <ColumnChart
          dense
          bars={HOURS.map((hour, i) => ({ label: hourLabel(hour), value: mine[i] ?? 0, other: theirs?.[i] }))}
          format={formatPercent}
          versus={versus}
        />
        {compared}
      </ChartCard>
    </div>
  );
}
