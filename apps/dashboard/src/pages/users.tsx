import { useState, type ReactNode } from "react";
import { Link } from "react-router";
import { ArrowDown, ArrowUp, SearchX, TriangleAlert, Watch } from "lucide-react";
import { Subject, type Bracelet } from "@evd/sdk";
import { WearerAvatar } from "@/components/avatar";
import { DemographicFilters, isFiltered, matches, noFilter } from "@/components/demographic-filters";
import { EmptyState } from "@/components/empty-state";
import { PageHeader } from "@/components/layout";
import { FiltersSkeleton, TableSkeleton } from "@/components/skeletons";
import { UnpairButton } from "@/components/unpair-button";
import { Card } from "@/components/ui/card";
import { Input } from "@/components/ui/input";
import { Loading } from "@/components/ui/skeleton";
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { countryName, genderWord, rankedBars, toSegment, type Segment } from "@/lib/audience";
import { isPaired, wearerName } from "@/lib/bracelets";
import { useReloadableBracelets, type LocatedBracelet } from "@/lib/locations";
import { loadPlaces, placeNamer } from "@/lib/places";
import { useApi } from "@/lib/use-api";
import { cn } from "@/lib/utils";

/** In the order of the table. What's undefined isn't known. */
const COLUMNS = [
  { key: "name", label: "Name" },
  { key: "age", label: "Age" },
  { key: "gender", label: "Gender" },
  { key: "country", label: "Country" },
  { key: "place", label: "Now at" },
  { key: "id", label: "Bracelet ID" },
] as const;

type Column = (typeof COLUMNS)[number]["key"];

interface User extends Record<Exclude<Column, "age" | "id">, string | undefined> {
  id: string;
  age: number | undefined;
  bracelet: Bracelet;
  segment: Segment;
}

interface Sorting {
  by: Column;
  descending: boolean;
}

function toUser({ bracelet, placeId }: LocatedBracelet, placeName: (id: number) => string, year: number): User {
  const { id, demographics } = bracelet;
  const segment = toSegment(demographics, 1, year);
  return {
    id,
    name: isPaired(bracelet) ? bracelet.displayName : undefined,
    age: segment.age,
    gender: genderWord(demographics?.gender),
    country: demographics?.country ? countryName(demographics.country) : undefined,
    place: placeId === undefined ? undefined : placeName(placeId),
    bracelet,
    segment,
  };
}

const collator = new Intl.Collator("en", { numeric: true });

type Value = string | number | undefined;

/** Unknown comes last. */
function compare(a: Value, b: Value): number {
  if (a === undefined || b === undefined) return Number(a === undefined) - Number(b === undefined);
  return collator.compare(String(a), String(b));
}

/** Unknown comes last whichever way it's sorted. */
function sorted(users: User[], { by, descending }: Sorting): User[] {
  return [...users].sort((a, b) => {
    const isReversed = descending && a[by] !== undefined && b[by] !== undefined;
    return (isReversed ? compare(b[by], a[by]) : compare(a[by], b[by])) || compare(a.name, b.name) || compare(a.id, b.id);
  });
}

function SortableHead({ column, sorting, onSort, children }: {
  column: Column;
  sorting: Sorting;
  onSort: (sorting: Sorting) => void;
  children: ReactNode;
}) {
  const isSorted = sorting.by === column;
  const descending = isSorted && sorting.descending;
  const Arrow = descending ? ArrowDown : ArrowUp;
  return (
    <TableHead aria-sort={isSorted ? (descending ? "descending" : "ascending") : undefined}>
      <button
        type="button"
        className={cn(
          "group -mx-2 inline-flex items-center gap-1 rounded-sm px-2 py-1 outline-none transition-colors hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring",
          isSorted && "text-foreground",
        )}
        onClick={() => onSort({ by: column, descending: isSorted && !descending })}
      >
        {children}
        <Arrow
          aria-hidden
          className={cn("size-3.5 transition-opacity", !isSorted && "opacity-0 group-hover:opacity-60 group-focus-visible:opacity-60")}
        />
      </button>
    </TableHead>
  );
}

const unknown = <span className="text-muted-foreground">–</span>;

export function Users() {
  const { state: bracelets, reload } = useReloadableBracelets();
  const places = useApi(loadPlaces, Subject.PLACES);
  const [query, setQuery] = useState("");
  const [filter, setFilter] = useState(noFilter);
  const [sorting, setSorting] = useState<Sorting>({ by: "name", descending: false });

  const header = (
    <PageHeader title="Users" description="Everyone with a bracelet, and bracelets nobody has paired yet. Pick someone to see where they've been and what they paid for.">
      <Input
        type="search"
        aria-label="Search users"
        placeholder="Name, place or ID"
        className="sm:w-64"
        value={query}
        onChange={(e) => setQuery(e.target.value)}
      />
    </PageHeader>
  );

  if (bracelets.status === "error") {
    return (
      <>
        {header}
        <Card>
          <EmptyState icon={TriangleAlert} title="Couldn't load users" description="The API didn't answer. This page tries again every 30 seconds." />
        </Card>
      </>
    );
  }
  if (bracelets.status === "loading" || places.status === "loading") {
    return (
      <>
        {header}
        <Loading className="mb-4 flex shrink-0 gap-2">
          <FiltersSkeleton />
        </Loading>
        <Card className="py-0">
          <Loading>
            <TableSkeleton columns={COLUMNS.map(({ label }) => label)} />
          </Loading>
        </Card>
      </>
    );
  }
  if (bracelets.data.length === 0) {
    return (
      <>
        {header}
        <Card>
          <EmptyState icon={Watch} title="No users yet" description="Someone appears here once they pair a bracelet in the app, and a bracelet once a basestation hears it." />
        </Card>
      </>
    );
  }

  const placeName = placeNamer(places.status === "ready" ? places.data : []);
  const year = new Date().getFullYear();
  const everyone = bracelets.data.map((located) => toUser(located, placeName, year));
  const needle = query.trim().toLowerCase();
  const found = everyone.filter(
    ({ bracelet, id, place, segment }) =>
      matches(filter, segment) && [wearerName(bracelet), id, place ?? ""].some((text) => text.toLowerCase().includes(needle)),
  );

  return (
    <>
      {header}
      <div className="mb-4 flex shrink-0 flex-wrap items-center gap-2">
        <DemographicFilters
          filter={filter}
          countries={rankedBars(everyone.map(({ segment }) => segment), "country").map((bar) => bar.label)}
          onChange={setFilter}
        />
        <p role="status" className="ml-auto text-sm text-muted-foreground tabular-nums">
          {needle !== "" || isFiltered(filter)
            ? `${found.length.toLocaleString("en")} of ${everyone.length.toLocaleString("en")}`
            : `${everyone.length.toLocaleString("en")} in total`}
        </p>
      </div>
      <Card className="py-0">
        {found.length === 0 ? (
          <EmptyState icon={SearchX} title="Nobody matches" description="No one fits this search and these filters." />
        ) : (
          <Table>
            <TableHeader>
              <TableRow>
                {COLUMNS.map(({ key, label }) => (
                  <SortableHead key={key} column={key} sorting={sorting} onSort={setSorting}>
                    {label}
                  </SortableHead>
                ))}
                <TableHead>
                  <span className="sr-only">Unpair</span>
                </TableHead>
              </TableRow>
            </TableHeader>
            <TableBody>
              {sorted(found, sorting).map(({ id, bracelet, age, gender, country, place }) => (
                <TableRow key={id} className="group relative hover:bg-accent/50">
                  <TableCell className="font-medium">
                    <Link
                      to={`/users/${id}`}
                      className="flex items-center gap-3 outline-none after:absolute after:inset-0 focus-visible:after:ring-2 focus-visible:after:ring-ring focus-visible:after:ring-inset"
                    >
                      <WearerAvatar bracelet={bracelet} className="-my-1" />
                      <span className={isPaired(bracelet) ? undefined : "font-normal text-muted-foreground"}>{wearerName(bracelet)}</span>
                    </Link>
                  </TableCell>
                  <TableCell className="tabular-nums">{age ?? unknown}</TableCell>
                  <TableCell>{gender ?? unknown}</TableCell>
                  <TableCell>{country ?? unknown}</TableCell>
                  <TableCell>{place ?? unknown}</TableCell>
                  <TableCell className="font-mono text-muted-foreground">{id}</TableCell>
                  <TableCell className="py-0 text-right">
                    {isPaired(bracelet) && (
                      <UnpairButton
                        bracelet={bracelet}
                        onUnpaired={reload}
                        className="relative size-8 text-muted-foreground opacity-0 group-hover:opacity-100 focus-visible:opacity-100"
                      />
                    )}
                  </TableCell>
                </TableRow>
              ))}
            </TableBody>
          </Table>
        )}
      </Card>
    </>
  );
}
