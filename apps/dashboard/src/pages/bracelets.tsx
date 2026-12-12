import { useState } from "react";
import { Link } from "react-router";
import { SearchX, TriangleAlert, Watch } from "lucide-react";
import { EmptyState } from "@/components/empty-state";
import { PageHeader } from "@/components/layout";
import { Card } from "@/components/ui/card";
import { Input } from "@/components/ui/input";
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { api } from "@/lib/api";
import { isPaired, wearerName } from "@/lib/bracelets";
import { useApi } from "@/lib/use-api";

const loadBracelets = () => api.bracelets.list({}).then((r) => r.bracelets);

export function Bracelets() {
  const bracelets = useApi(loadBracelets);
  const [query, setQuery] = useState("");

  const all = bracelets.status === "ready" ? bracelets.data : [];
  const needle = query.trim().toLowerCase();
  const matches = all.filter((b) => `${wearerName(b)} ${b.id}`.toLowerCase().includes(needle));

  return (
    <>
      <PageHeader title="Bracelets" description="Everyone with a bracelet, and bracelets nobody has paired yet. Pick someone to see where they've been and what they paid for.">
        <Input
          type="search"
          aria-label="Search bracelets"
          placeholder="Name or ID"
          className="sm:w-64"
          value={query}
          onChange={(e) => setQuery(e.target.value)}
        />
      </PageHeader>
      <Card className="py-0">
        {bracelets.status === "error" ? (
          <EmptyState
            icon={TriangleAlert}
            title="Couldn't load bracelets"
            description="The API didn't answer. This page tries again every 30 seconds."
          />
        ) : bracelets.status === "ready" && all.length === 0 ? (
          <EmptyState icon={Watch} title="No bracelets yet" description="A bracelet appears here once a basestation hears it or someone pairs it in the app." />
        ) : bracelets.status === "ready" && matches.length === 0 ? (
          <EmptyState icon={SearchX} title="No matches" description={`No name or ID contains “${query.trim()}”.`} />
        ) : (
          <Table>
            <TableHeader>
              <TableRow>
                <TableHead>Name</TableHead>
                <TableHead>Bracelet ID</TableHead>
              </TableRow>
            </TableHeader>
            <TableBody>
              {matches.map((bracelet) => (
                <TableRow key={bracelet.id} className="relative hover:bg-accent/50">
                  <TableCell className="font-medium">
                    <Link
                      to={`/bracelets/${bracelet.id}`}
                      className="outline-none after:absolute after:inset-0 focus-visible:after:ring-2 focus-visible:after:ring-ring focus-visible:after:ring-inset"
                    >
                      <span className={isPaired(bracelet) ? undefined : "font-normal text-muted-foreground"}>{wearerName(bracelet)}</span>
                    </Link>
                  </TableCell>
                  <TableCell className="font-mono text-muted-foreground">{bracelet.id}</TableCell>
                </TableRow>
              ))}
            </TableBody>
          </Table>
        )}
      </Card>
    </>
  );
}
