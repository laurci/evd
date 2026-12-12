import { useState } from "react";
import { ChartCard, Choice, GridLegend, HeatGrid, heatOf } from "@/components/insight-charts";
import { AGE_BANDS, GENDERS, NOT_GIVEN } from "@/lib/audience";
import { difference, type Trait } from "@/lib/findings";
import { GUEST_TYPES, MIN_PEOPLE, average, groupBy, type Activity, type Audience, type Dimension } from "@/lib/insights";

const SEGMENTS = [
  { value: "age", label: "Age" },
  { value: "gender", label: "Gender" },
  { value: "country", label: "Country" },
  { value: "type", label: "Guest type" },
] as const;

const ORDER = [...AGE_BANDS, ...GENDERS, ...GUEST_TYPES.map(({ type }) => type)];

/** Who prefers what: a row for every segment, and how much more or less than the average of these people they do each thing. */
export function SegmentGrid({ title, description, people, audience, columns, without = [], onPick }: {
  title: string;
  description: string;
  people: Activity[];
  audience: Audience;
  columns: { key: string; label: string; trait: Pick<Trait, "of" | "format"> }[];
  /** Segments that make no sense here. One that everybody is in because it was picked is left out anyway. */
  without?: Dimension[];
  onPick: (dimension: Dimension, value: string) => void;
}) {
  const segments = SEGMENTS.filter(({ value }) => !without.includes(value) && audience[value].length !== 1);
  const [picked, setPicked] = useState<(typeof SEGMENTS)[number]["value"]>("age");
  const dimension = segments.find(({ value }) => value === picked)?.value ?? segments[0]?.value;
  if (!dimension) return null;
  const groups = groupBy(people, dimension);
  const rank = (value: string) => (ORDER.includes(value) ? ORDER.indexOf(value) : ORDER.length - (groups.get(value)?.length ?? 0) / people.length);
  const known = [...groups].filter(([value]) => value !== NOT_GIVEN);
  const rows = known.filter(([, members]) => members.length >= MIN_PEOPLE).sort(([a], [b]) => rank(a) - rank(b));
  const left = known.length - rows.length;
  const cells = new Map(
    columns.map(({ key, trait }) => {
      const usual = average(people, trait.of);
      return [key, { trait, usual, rows: new Map(rows.map(([value, members]) => [value, difference(members, people, trait)])) }];
    }),
  );
  return (
    <ChartCard
      title={title}
      description={description}
      className="lg:col-span-2"
      tools={<Choice label="Rows" options={segments} value={dimension} onChange={setPicked} />}
    >
      {rows.length === 0 ? (
        <p className="py-6 text-sm text-muted-foreground">There are too few people here to split them up.</p>
      ) : (
        <HeatGrid
          compared
          title={SEGMENTS.find(({ value }) => value === dimension)?.label ?? ""}
          rows={rows.map(([value, members]) => ({ key: value, label: value, note: members.length.toLocaleString("en") }))}
          columns={columns}
          onPickRow={(value) => onPick(dimension, value)}
          cell={(row, column) => {
            const { trait, usual, rows } = cells.get(column)!;
            const { value, z } = rows.get(row)!;
            return {
              heat: heatOf(value, usual, z),
              text: trait.format(value),
              tip: (
                <>
                  <span className="font-semibold">{trait.format(value)}</span> <span className="text-muted-foreground">{row}</span>
                  <div>
                    <span className="font-semibold">{trait.format(usual)}</span> <span className="text-muted-foreground">on average</span>
                  </div>
                </>
              ),
            };
          }}
        />
      )}
      <div className="flex flex-wrap items-center justify-between gap-x-6">
        <p className="mt-3 text-xs text-muted-foreground">
          Colors are pale where there are too few people to be sure.
          {left > 0 && ` ${left} with fewer than ${MIN_PEOPLE} people ${left === 1 ? "is" : "are"} left out.`}
        </p>
        <GridLegend compared less="Less than average" more="More" />
      </div>
    </ChartCard>
  );
}
