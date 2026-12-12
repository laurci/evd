import { useMemo } from "react";
import { Link } from "react-router";
import { Users } from "lucide-react";
import { ColumnChart } from "@/components/charts";
import { EmptyState } from "@/components/empty-state";
import { ChartCard } from "@/components/insight-charts";
import type { Slice } from "@/components/insights/slice";
import { SortTable } from "@/components/sort-table";
import { Card } from "@/components/ui/card";
import { formatCents, formatDuration, formatPercent } from "@/lib/format";
import { average, ranked, tally, togetherness, type Activity } from "@/lib/insights";

const favorite = <K,>(members: Activity[], of: (member: Activity) => ReadonlyMap<K, number>): K | undefined =>
  ranked(tally(members.flatMap((member) => [...of(member)])))[0]?.[0];

/** Every group that one of these people is in, with all of its members. */
export function Groups({ insights, everyone, people, placeName }: Slice) {
  const rows = useMemo(() => {
    const [chosen, byId] = [new Set(people.map(({ id }) => id)), new Map(everyone.map((activity) => [activity.id, activity]))];
    return insights.groups
      .filter(({ members }) => members.some((member) => chosen.has(member)))
      .map(({ id, name, members }) => {
        const there = members.flatMap((member) => byId.get(member) ?? []);
        const place = favorite(there, ({ msAt }) => msAt);
        return {
          id,
          name,
          size: members.length,
          together: there.length > 1 ? togetherness(there).share : undefined,
          ms: average(there, ({ ms }) => ms),
          cents: average(there, ({ cents }) => cents),
          place: place === undefined ? undefined : placeName(place),
          item: favorite(there, ({ units }) => units),
        };
      });
  }, [insights.groups, everyone, people, placeName]);

  if (rows.length === 0) {
    return (
      <Card>
        <EmptyState icon={Users} title="None of them is in a group" description="Groups show up here once friends team up in the app." />
      </Card>
    );
  }

  const sizeOf = ({ groups }: Activity) => Math.max(1, ...groups.map(({ members }) => members.length));
  const bySize = Array.from({ length: Math.max(...people.map(sizeOf)) }, (_, i) => ({ size: i + 1, members: people.filter((activity) => sizeOf(activity) === i + 1) }));
  const sizeBars = (of: (activity: Activity) => number) =>
    bySize.map(({ size, members }) => ({
      label: size === 1 ? "On their own" : `${size} people`,
      value: average(members, of),
      note: `${members.length.toLocaleString("en")} of them`,
    }));

  return (
    <div className="grid gap-3 lg:grid-cols-2">
      <ChartCard title="Spending by group size" description="How much an average one of them spent.">
        <ColumnChart bars={sizeBars(({ cents }) => cents)} format={formatCents} />
      </ChartCard>
      <ChartCard title="Time there by group size" description="For how many hours an average one of them was there.">
        <ColumnChart bars={sizeBars(({ ms }) => ms / 3_600_000)} format={(hours) => hours.toFixed(1)} />
      </ChartCard>
      <Card className="gap-0 py-0 lg:col-span-2">
        <SortTable
          rows={rows}
          keyOf={({ id }) => id}
          columns={[
            {
              label: "Group",
              by: ({ name }) => name,
              show: ({ id, name }) => (
                <Link to={`/groups/${id}`} className="rounded-sm font-medium outline-none hover:text-primary hover:underline focus-visible:ring-2 focus-visible:ring-ring">
                  {name}
                </Link>
              ),
            },
            { label: "People", numeric: true, by: ({ size }) => size, show: ({ size }) => size },
            { label: "Time together", numeric: true, by: ({ together }) => together, show: ({ together }) => (together === undefined ? "–" : formatPercent(together)) },
            { label: "Time there each", numeric: true, by: ({ ms }) => ms, show: ({ ms }) => formatDuration(ms) },
            { label: "Spent each", numeric: true, by: ({ cents }) => cents, show: ({ cents }) => formatCents(cents) },
            { label: "Favorite place", by: ({ place }) => place, show: ({ place }) => place ?? "–" },
            { label: "Favorite product", by: ({ item }) => item, show: ({ item }) => item ?? "–" },
          ]}
        />
      </Card>
    </div>
  );
}
