import { useState, type FormEvent } from "react";
import { CreditCard, TriangleAlert } from "lucide-react";
import { Link } from "react-router";
import { Subject } from "@evd/sdk";
import { EmptyState } from "@/components/empty-state";
import { PageHeader } from "@/components/layout";
import { TableSkeleton } from "@/components/skeletons";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";
import { Input } from "@/components/ui/input";
import { Select } from "@/components/ui/select";
import { Loading } from "@/components/ui/skeleton";
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import type { Crowd } from "@/lib/api";
import { useFestivals } from "@/lib/festivals";
import { formatCents } from "@/lib/format";
import { loadPlaces, placeNamer } from "@/lib/places";
import { useApi, useReloadable } from "@/lib/use-api";

const loadMerchants = ({ api, festivalId }: Crowd) => api.payments.listMerchants({ festivalId }).then((r) => r.merchants);

export function Payments() {
  const { crowd } = useFestivals();
  const { state: merchants, reload } = useReloadable(loadMerchants, { subject: Subject.MERCHANTS });
  const places = useApi(loadPlaces, Subject.PLACES);
  const [name, setName] = useState("");
  const [placeId, setPlaceId] = useState(0);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string>();

  async function create(event: FormEvent) {
    event.preventDefault();
    setBusy(true);
    setError(undefined);
    try {
      await crowd.api.payments.createMerchant({ name, placeId, festivalId: crowd.festivalId });
      setName("");
      await reload();
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
    }
  }

  const header = (
    <PageHeader
      title="Payments"
      description={
        crowd.demo
          ? "Merchants and their link codes. Pick one to see what it sells and who buys it. The ones here are made up, so the terminal app doesn't accept their codes."
          : "Merchants and the codes that link their terminal app. Pick one to see what it sells and who buys it."
      }
    >
      <form onSubmit={create} className="flex flex-wrap items-center gap-2">
        <Input aria-label="Merchant name" placeholder="Merchant name" className="sm:w-48" value={name} onChange={(e) => setName(e.target.value)} />
        <Select aria-label="Place" className="sm:w-44" value={placeId} onChange={(e) => setPlaceId(Number(e.target.value))}>
          <option value={0}>No place</option>
          {places.status === "ready" && places.data.map((place) => (
            <option key={place.id} value={place.id}>
              {place.name}
            </option>
          ))}
        </Select>
        <Button type="submit" disabled={busy || name.trim() === ""}>
          Add merchant
        </Button>
      </form>
    </PageHeader>
  );

  if (merchants.status === "error") {
    return (
      <>
        {header}
        <Card>
          <EmptyState icon={TriangleAlert} title="Couldn't load merchants" description="The API didn't answer. This page tries again every 30 seconds." />
        </Card>
      </>
    );
  }
  if (merchants.status === "loading" || places.status === "loading") {
    return (
      <>
        {header}
        <Card className="py-0">
          <Loading>
            <TableSkeleton columns={["Merchant", "Place", "Sells", "Link code"]} />
          </Loading>
        </Card>
      </>
    );
  }

  const placeName = places.status === "ready" ? placeNamer(places.data) : () => "";
  return (
    <>
      {header}
      {error && <p className="mb-3 text-sm text-destructive">{error}</p>}
      <Card className="py-0">
        {merchants.data.length === 0 ? (
          <EmptyState icon={CreditCard} title="No merchants yet" description="Add one above, then type its link code into the merchant app." />
        ) : (
          <Table>
            <TableHeader>
              <TableRow>
                <TableHead>Merchant</TableHead>
                <TableHead>Place</TableHead>
                <TableHead>Sells</TableHead>
                <TableHead>Link code</TableHead>
              </TableRow>
            </TableHeader>
            <TableBody>
              {merchants.data.map((merchant) => (
                <TableRow key={merchant.id} className="relative align-top hover:bg-accent/50">
                  <TableCell className="font-medium">
                    <Link
                      to={`/payments/${merchant.id}`}
                      className="outline-none after:absolute after:inset-0 focus-visible:after:ring-2 focus-visible:after:ring-ring focus-visible:after:ring-inset"
                    >
                      {merchant.name}
                    </Link>
                  </TableCell>
                  <TableCell className="text-muted-foreground">{merchant.placeId === 0 ? "–" : placeName(merchant.placeId)}</TableCell>
                  <TableCell className="min-w-64 whitespace-normal text-muted-foreground">
                    {merchant.items.length === 0
                      ? "Nothing yet"
                      : merchant.items.map((item) => `${item.name} ${formatCents(item.priceCents)}`).join(", ")}
                  </TableCell>
                  <TableCell className="font-mono tracking-wider">
                    <span className="relative">{merchant.linkCode}</span>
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
