import { useState } from "react";
import { Link } from "react-router";
import { SearchX } from "lucide-react";
import { Avatar } from "@/components/avatar";
import { EmptyState } from "@/components/empty-state";
import type { Slice } from "@/components/insights/slice";
import { SortTable } from "@/components/sort-table";
import { Card } from "@/components/ui/card";
import { Input } from "@/components/ui/input";
import { NOT_GIVEN, ONE_OF, type Segment } from "@/lib/audience";
import { formatCents, formatDuration } from "@/lib/format";
import { guestType, ranked } from "@/lib/insights";

/** So that thousands of people don't slow the page down. */
const MOST_ROWS = 500;

const countryOf = ({ country }: Segment) => (country === NOT_GIVEN ? undefined : country);

export function People({ people, placeName }: Slice) {
  const [query, setQuery] = useState("");
  const needle = query.trim().toLowerCase();
  const rows = people
    .filter(({ name }) => name.toLowerCase().includes(needle))
    .map((activity) => {
      const [place] = ranked(activity.msAt);
      const [item] = ranked(activity.units);
      return { ...activity, place: place && placeName(place[0]), item: item?.[0] };
    });
  return (
    <>
      <div className="mb-3 flex items-center justify-between gap-4">
        <Input type="search" aria-label="Search people" placeholder="Name" className="w-64" value={query} onChange={(e) => setQuery(e.target.value)} />
        {rows.length > MOST_ROWS && <p className="text-sm text-muted-foreground">Showing the first {MOST_ROWS}. Sort or narrow them down to see others.</p>}
      </div>
      <Card className="gap-0 py-0">
        {rows.length === 0 ? (
          <EmptyState icon={SearchX} title="No matches" description={`Nobody here is called “${query.trim()}”.`} />
        ) : (
          <SortTable
            rows={rows}
            limit={MOST_ROWS}
            keyOf={({ id }) => id}
            columns={[
              {
                label: "Name",
                by: ({ name }) => name,
                show: ({ id, name, photoId }) => (
                  <span className="flex items-center gap-3">
                    <Avatar name={name} photoId={photoId} className="-my-1" />
                    <Link to={`/users/${id}`} className="rounded-sm font-medium outline-none hover:text-primary hover:underline focus-visible:ring-2 focus-visible:ring-ring">
                      {name}
                    </Link>
                  </span>
                ),
              },
              { label: "Age", by: ({ segment }) => segment.age, show: ({ segment }) => segment.age ?? "–" },
              { label: "Gender", by: ({ segment }) => ONE_OF.get(segment.gender), show: ({ segment }) => ONE_OF.get(segment.gender) ?? "–" },
              { label: "Country", by: ({ segment }) => countryOf(segment), show: ({ segment }) => countryOf(segment) ?? "–" },
              { label: "Guest type", by: ({ type }) => type, show: ({ type }) => guestType(type) },
              { label: "Time there", numeric: true, by: ({ ms }) => ms, show: ({ ms }) => formatDuration(ms) },
              { label: "Places", numeric: true, by: ({ msAt }) => msAt.size, show: ({ msAt }) => msAt.size },
              { label: "Favorite place", by: ({ place }) => place, show: ({ place }) => place ?? "–" },
              { label: "Spent", numeric: true, by: ({ cents }) => cents, show: ({ cents }) => formatCents(cents) },
              { label: "Favorite product", by: ({ item }) => item, show: ({ item }) => item ?? "–" },
            ]}
          />
        )}
      </Card>
    </>
  );
}
