import { useState, type ReactNode } from "react";
import { Link } from "react-router";
import { ArrowDown, ArrowUp, BellRing, SearchX, TriangleAlert, UserRound, Watch } from "lucide-react";
import { Subject, type Person } from "@evd/sdk";
import { Avatar, UnpairedAvatar } from "@/components/avatar";
import { DemographicFilters, isFiltered, matches, noFilter } from "@/components/demographic-filters";
import { EmptyState } from "@/components/empty-state";
import { NotifyDialog } from "@/components/notify-dialog";
import { PageHeader } from "@/components/layout";
import { FiltersSkeleton, TableSkeleton } from "@/components/skeletons";
import { UnpairButton } from "@/components/unpair-button";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";
import { Input } from "@/components/ui/input";
import { Loading, Skeleton } from "@/components/ui/skeleton";
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { Tabs } from "@/components/ui/tabs";
import { countryName, genderWord, rankedBars, toSegment, type Segment } from "@/lib/audience";
import { useEveryone, type LocatedPerson, type UnpairedBracelet } from "@/lib/people";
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
  { key: "bracelet", label: "Bracelet ID" },
] as const;

type Column = (typeof COLUMNS)[number]["key"];

interface User extends Record<Exclude<Column, "age" | "name">, string | undefined> {
  name: string;
  age: number | undefined;
  person: Person;
  segment: Segment;
}

interface Sorting {
  by: Column;
  descending: boolean;
}

function toUser({ person, name, placeId }: LocatedPerson, placeName: (id: number) => string, year: number): User {
  const demographics = person.profile?.demographics;
  const segment = toSegment(demographics, 1, year);
  return {
    name,
    age: segment.age,
    gender: genderWord(demographics?.gender),
    country: demographics?.country ? countryName(demographics.country) : undefined,
    place: placeId === undefined ? undefined : placeName(placeId),
    bracelet: person.bracelets.map(({ id }) => id).join(", ") || undefined,
    person,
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
    return (isReversed ? compare(b[by], a[by]) : compare(a[by], b[by])) || compare(a.name, b.name) || a.person.id - b.person.id;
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

const rowLink =
  "flex items-center gap-3 outline-none after:absolute after:inset-0 focus-visible:after:ring-2 focus-visible:after:ring-ring focus-visible:after:ring-inset";

function PeopleTable({ users, onUnpaired }: { users: User[]; onUnpaired: () => Promise<void> }) {
  const [sorting, setSorting] = useState<Sorting>({ by: "name", descending: false });
  return (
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
        {sorted(users, sorting).map(({ person, name, age, gender, country, place, bracelet }) => (
          <TableRow key={person.id} className="group relative hover:bg-accent/50">
            <TableCell className="font-medium">
              <Link to={`/users/${person.id}`} className={rowLink}>
                <Avatar name={name} photoId={person.photoId} className="-my-1" />
                {name}
              </Link>
            </TableCell>
            <TableCell className="tabular-nums">{age ?? unknown}</TableCell>
            <TableCell>{gender ?? unknown}</TableCell>
            <TableCell>{country ?? unknown}</TableCell>
            <TableCell>{place ?? unknown}</TableCell>
            <TableCell className={cn("text-muted-foreground", bracelet && "font-mono")}>{bracelet ?? "No bracelet"}</TableCell>
            <TableCell className="py-0 text-right">
              {person.bracelets.map(({ id }) => (
                <UnpairButton
                  key={id}
                  bracelet={id}
                  wearer={name}
                  onUnpaired={onUnpaired}
                  className="relative size-8 text-muted-foreground opacity-0 group-hover:opacity-100 focus-visible:opacity-100"
                />
              ))}
            </TableCell>
          </TableRow>
        ))}
      </TableBody>
    </Table>
  );
}

function UnpairedTable({ bracelets, placeName }: { bracelets: UnpairedBracelet[]; placeName: (id: number) => string }) {
  return (
    <Table>
      <TableHeader>
        <TableRow>
          <TableHead>Bracelet ID</TableHead>
          <TableHead>Now at</TableHead>
        </TableRow>
      </TableHeader>
      <TableBody>
        {bracelets.map(({ id, placeId }) => (
          <TableRow key={id} className="relative hover:bg-accent/50">
            <TableCell className="font-mono">
              <Link to={`/users/${id}`} className={rowLink}>
                <UnpairedAvatar className="-my-1" />
                {id}
              </Link>
            </TableCell>
            <TableCell>{placeName(placeId)}</TableCell>
          </TableRow>
        ))}
      </TableBody>
    </Table>
  );
}

const nobodyMatches = <EmptyState icon={SearchX} title="Nobody matches" description="No one fits this search and these filters." />;

type Tab = "people" | "unpaired";

export function Users() {
  const { state: everyone, reload } = useEveryone();
  const places = useApi(loadPlaces, Subject.PLACES);
  const [tab, setTab] = useState<Tab>("people");
  const [query, setQuery] = useState("");
  const [filter, setFilter] = useState(noFilter);
  const [notifying, setNotifying] = useState(false);

  const header = (
    <PageHeader title="Users" description="Everyone who signed up in the app. Pick someone to see where they've been and what they paid for.">
      <Input
        type="search"
        aria-label="Search users"
        placeholder="Name, place or ID"
        className="sm:w-64"
        value={query}
        onChange={(e) => setQuery(e.target.value)}
      />
      {everyone.status === "ready" && (
        <Button variant="outline" onClick={() => setNotifying(true)}>
          <BellRing />
          Send notification
        </Button>
      )}
    </PageHeader>
  );

  if (everyone.status === "error") {
    return (
      <>
        {header}
        <Card>
          <EmptyState icon={TriangleAlert} title="Couldn't load users" description="The API didn't answer. This page tries again every 30 seconds." />
        </Card>
      </>
    );
  }
  if (everyone.status === "loading" || places.status === "loading") {
    return (
      <>
        {header}
        <Loading className="mb-6 flex h-[1.9375rem] shrink-0 gap-6 border-b px-3">
          <Skeleton className="h-3.5 w-16" />
          <Skeleton className="h-3.5 w-36" />
        </Loading>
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

  const { people, unpaired } = everyone.data;
  const placeName = placeNamer(places.status === "ready" ? places.data : []);
  const year = new Date().getFullYear();
  const users = people.map((person) => toUser(person, placeName, year));
  const needle = query.trim().toLowerCase();
  const hasNeedle = (...texts: (string | undefined)[]) => texts.some((text) => text?.toLowerCase().includes(needle));
  const found = users.filter(({ name, bracelet, place, segment }) => matches(filter, segment) && hasNeedle(name, bracelet, place));
  const foundUnpaired = unpaired.filter(({ id, placeId }) => hasNeedle(id, placeName(placeId)));
  const count = (number: number) => <span className="ml-1.5 text-muted-foreground tabular-nums">{number.toLocaleString("en")}</span>;

  return (
    <>
      {header}
      {notifying && (
        <NotifyDialog
          shown={found.flatMap(({ person }) => person.bracelets.map(({ id }) => id))}
          filtered={needle !== "" || isFiltered(filter)}
          places={places.status === "ready" ? places.data : []}
          onClose={() => setNotifying(false)}
        />
      )}
      <Tabs
        label="Users"
        tabs={[
          { value: "people", label: <>People{count(people.length)}</> },
          { value: "unpaired", label: <>Unpaired bracelets{count(unpaired.length)}</> },
        ]}
        selected={tab}
        onSelect={setTab}
        className="mb-6"
      />
      {tab === "unpaired" ? (
        <Card role="tabpanel" className="py-0">
          {unpaired.length === 0 ? (
            <EmptyState icon={Watch} title="No unpaired bracelets around" description="A bracelet that nobody wears shows up here while a basestation hears it." />
          ) : foundUnpaired.length === 0 ? (
            nobodyMatches
          ) : (
            <UnpairedTable bracelets={foundUnpaired} placeName={placeName} />
          )}
        </Card>
      ) : people.length === 0 ? (
        <Card role="tabpanel">
          <EmptyState icon={UserRound} title="No users yet" description="Someone appears here once they sign up in the app and fill in their profile." />
        </Card>
      ) : (
        <>
          <div className="mb-4 flex shrink-0 flex-wrap items-center gap-2">
            <DemographicFilters
              filter={filter}
              countries={rankedBars(users.map(({ segment }) => segment), "country").map((bar) => bar.label)}
              onChange={setFilter}
            />
            {(needle !== "" || isFiltered(filter)) && (
              <p role="status" className="ml-auto text-sm text-muted-foreground tabular-nums">
                {`${found.length.toLocaleString("en")} of ${users.length.toLocaleString("en")}`}
              </p>
            )}
          </div>
          <Card role="tabpanel" className="py-0">
            {found.length === 0 ? nobodyMatches : <PeopleTable users={found} onUnpaired={reload} />}
          </Card>
        </>
      )}
    </>
  );
}
