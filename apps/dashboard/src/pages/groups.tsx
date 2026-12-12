import { useState } from "react";
import { Link } from "react-router";
import { SearchX, TriangleAlert, Users } from "lucide-react";
import { Subject } from "@evd/sdk";
import { Avatar } from "@/components/avatar";
import { EmptyState } from "@/components/empty-state";
import { PageHeader } from "@/components/layout";
import { StatsSkeleton, TableSkeleton } from "@/components/skeletons";
import { Stat, Stats } from "@/components/stats";
import { Card } from "@/components/ui/card";
import { Input } from "@/components/ui/input";
import { Loading } from "@/components/ui/skeleton";
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import type { Crowd } from "@/lib/api";
import { isPaired, wearerName } from "@/lib/bracelets";
import { useLocatedBracelets } from "@/lib/locations";
import { loadPlaces, placeNamer } from "@/lib/places";
import { useApi } from "@/lib/use-api";
import { cn } from "@/lib/utils";

const loadGroups = ({ api, festivalId }: Crowd) => api.groups.list({ festivalId }).then((r) => r.groups);

interface Whereabouts {
  together: boolean;
  text: string;
}

function whereabouts(places: (string | undefined)[]): Whereabouts {
  const counts = new Map<string, number>();
  for (const place of places) {
    if (place !== undefined) counts.set(place, (counts.get(place) ?? 0) + 1);
  }
  const ranked = [...counts].sort((a, b) => b[1] - a[1] || a[0].localeCompare(b[0]));
  const [first] = ranked;
  if (!first) return { together: false, text: "Not heard lately" };
  if (places.length > 1 && first[1] === places.length) return { together: true, text: `All at ${first[0]}` };
  return { together: false, text: ranked.map(([place, people]) => `${people} at ${place}`).join(", ") };
}

export function Groups() {
  const groups = useApi(loadGroups, Subject.GROUPS);
  const places = useApi(loadPlaces, Subject.PLACES);
  const bracelets = useLocatedBracelets();
  const [query, setQuery] = useState("");

  const header = (
    <PageHeader title="Groups" description="Friends who are at the festival together, and where they are.">
      <Input
        type="search"
        aria-label="Search groups"
        placeholder="Group or member"
        className="sm:w-64"
        value={query}
        onChange={(e) => setQuery(e.target.value)}
      />
    </PageHeader>
  );

  if (groups.status === "error" || places.status === "error" || bracelets.status === "error") {
    return (
      <>
        {header}
        <Card>
          <EmptyState
            icon={TriangleAlert}
            title="Couldn't load groups"
            description="The API didn't answer. This page tries again every 30 seconds."
          />
        </Card>
      </>
    );
  }
  if (groups.status === "loading" || places.status === "loading" || bracelets.status === "loading") {
    return (
      <>
        {header}
        <StatsSkeleton labels={["Groups", "In a group", "Average size", "Together now"]} />
        <Card className="py-0">
          <Loading>
            <TableSkeleton columns={["Group", "People", "Where", "Members"]} />
          </Loading>
        </Card>
      </>
    );
  }

  if (groups.data.length === 0) {
    return (
      <>
        {header}
        <Card>
          <EmptyState icon={Users} title="No groups yet" description="A group appears here once friends team up in the app." />
        </Card>
      </>
    );
  }

  const placeName = placeNamer(places.data);
  const wearers = new Map(bracelets.data.map((located) => [located.bracelet.id, located]));
  const rows = groups.data.map(({ id, name, members }) => ({
    id,
    name,
    members: members.map((id) => {
      const wearer = wearers.get(id);
      return { id, name: wearer ? wearerName(wearer.bracelet) : id, photoId: wearer?.bracelet.photoId };
    }),
    where: whereabouts(
      members.map((member) => {
        const placeId = wearers.get(member)?.placeId;
        return placeId === undefined ? undefined : placeName(placeId);
      }),
    ),
  }));
  const paired = bracelets.data.filter((b) => isPaired(b.bracelet)).length;
  const grouped = new Set(groups.data.flatMap((g) => g.members)).size;
  const memberships = rows.reduce((sum, row) => sum + row.members.length, 0);
  const needle = query.trim().toLowerCase();
  const shown = rows.filter((row) => [row.name, ...row.members.map((m) => m.name)].some((text) => text.toLowerCase().includes(needle)));

  return (
    <>
      {header}
      <Stats>
        <Stat label="Groups" value={rows.length.toLocaleString("en")} hint="made so far" />
        <Stat
          label="In a group"
          value={paired === 0 ? "–" : `${Math.round((grouped / paired) * 100)}%`}
          hint={`${grouped.toLocaleString("en")} of ${paired.toLocaleString("en")} bracelets`}
        />
        <Stat label="Average size" value={(memberships / rows.length).toFixed(1)} hint="people per group" />
        <Stat
          label="Together now"
          value={rows.filter((row) => row.where.together).length.toLocaleString("en")}
          hint="groups all at one place"
        />
      </Stats>
      <Card className="py-0">
        {shown.length === 0 ? (
          <EmptyState icon={SearchX} title="No matches" description={`No group or member contains “${query.trim()}”.`} />
        ) : (
          <Table>
            <TableHeader>
              <TableRow>
                <TableHead>Group</TableHead>
                <TableHead>People</TableHead>
                <TableHead>Where</TableHead>
                <TableHead>Members</TableHead>
              </TableRow>
            </TableHeader>
            <TableBody>
              {shown.map((row) => (
                <TableRow key={row.id} className="align-top">
                  <TableCell className="font-medium">
                    <Link to={`/groups/${row.id}`} className="rounded-sm outline-none hover:text-primary hover:underline focus-visible:ring-2 focus-visible:ring-ring">
                      {row.name}
                    </Link>
                  </TableCell>
                  <TableCell className="tabular-nums">{row.members.length}</TableCell>
                  <TableCell className={cn("min-w-48 whitespace-normal", !row.where.together && "text-muted-foreground")}>
                    {row.where.text}
                  </TableCell>
                  <TableCell className="min-w-64 whitespace-normal text-muted-foreground">
                    <ul className="flex flex-wrap gap-x-4 gap-y-2">
                      {row.members.map(({ id, name, photoId }) => (
                        <li key={id} className="flex items-center gap-2">
                          <Avatar name={name} photoId={photoId} className="-my-1 size-6" />
                          <Link to={`/users/${id}`} className="rounded-sm outline-none hover:text-primary hover:underline focus-visible:ring-2 focus-visible:ring-ring">
                            {name}
                          </Link>
                        </li>
                      ))}
                    </ul>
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
