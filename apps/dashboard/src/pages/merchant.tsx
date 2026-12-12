import { useMemo, useRef, type ReactNode } from "react";
import { ArrowRight, ChevronLeft, CreditCard, Store, TriangleAlert, Utensils } from "lucide-react";
import { Link, useNavigate, useParams, useSearchParams } from "react-router";
import { Subject, type Merchant as Seller } from "@evd/sdk";
import { BarList, ColumnChart, VersusLegend, type Bar } from "@/components/charts";
import { EmptyState } from "@/components/empty-state";
import { ChartCard, Findings, GridLegend, HeatGrid, heatOf, type GridCell } from "@/components/insight-charts";
import { PageHeader } from "@/components/layout";
import { StatsSkeleton, TableSkeleton } from "@/components/skeletons";
import { Stat, Stats } from "@/components/stats";
import { Button } from "@/components/ui/button";
import { Card, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { Select } from "@/components/ui/select";
import { Loading } from "@/components/ui/skeleton";
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { AGE_BANDS, GENDERS, NOT_GIVEN, ONE_OF } from "@/lib/audience";
import { buys, keenest, type Finding } from "@/lib/findings";
import { formatCents, formatCount, formatPercent } from "@/lib/format";
import {
  MIN_PEOPLE,
  HOURS,
  activitiesIn,
  boughtTogether,
  groupBy,
  hourLabel,
  loadInsights,
  shareOf,
  sum,
  tally,
  type Activity,
  type Dimension,
  type Insights,
  type Purchase,
} from "@/lib/insights";
import { describe, insightsUrl } from "@/lib/insights-view";
import { placeNamer } from "@/lib/places";
import { useApi } from "@/lib/use-api";
import { cn } from "@/lib/utils";

const ALWAYS = { day: undefined, part: undefined };

/** What someone did, with only what they bought from one merchant. */
function buyingAt(merchant: number, activity: Activity): Activity {
  const purchases = activity.purchases.filter(({ merchantId }) => merchantId === merchant);
  const lines = purchases.flatMap((purchase) => purchase.lines);
  return {
    ...activity,
    purchases,
    cents: sum(purchases.map(({ cents }) => cents)),
    units: tally(lines.map(({ name, quantity }) => [name, quantity])),
    centsOn: tally(lines.map(({ name, quantity, priceCents }) => [name, quantity * priceCents])),
  };
}

interface Product {
  name: string;
  /** Undefined once it's off the menu. */
  priceCents: number | undefined;
  units: number;
  cents: number;
  buyers: Activity[];
  /** Keenest first. */
  keen: Finding[];
}

/** Everything that is for sale or was sold, best-selling first. */
function productsOf({ items }: Seller, people: Activity[]): Product[] {
  const prices = new Map(items.map(({ name, priceCents }) => [name, priceCents]));
  const units = tally(people.flatMap((person) => [...person.units]));
  const cents = tally(people.flatMap((person) => [...person.centsOn]));
  return [...new Set([...units.keys(), ...prices.keys()])]
    .map((name) => ({
      name,
      priceCents: prices.get(name),
      units: units.get(name) ?? 0,
      cents: cents.get(name) ?? 0,
      buyers: people.filter((person) => person.units.has(name)),
      keen: units.has(name) ? keenest(people, buys(name)) : [],
    }))
    .sort((a, b) => b.cents - a.cents || a.name.localeCompare(b.name));
}

/** In the order of the hours of a festival day. */
function byHour(people: Activity[], amount: (purchase: Purchase) => number): Bar[] {
  const amounts = tally(people.flatMap(({ purchases }) => purchases.map((purchase) => [purchase.at.getHours(), amount(purchase)] as const)));
  return HOURS.map((hour) => ({ label: hourLabel(hour), value: amounts.get(hour) ?? 0 }));
}

/** Which share of the people with each value bought it, next to the share of everyone. */
function shareBars(people: Activity[], dimension: Dimension, product: string, usual: number): Bar[] {
  return [...groupBy(people, dimension)]
    .filter(([, group]) => group.length >= MIN_PEOPLE)
    .map(([label, group]) => {
      const buyers = group.filter(({ units }) => units.has(product)).length;
      return {
        label,
        value: buyers / group.length,
        other: usual,
        unknown: label === NOT_GIVEN,
        note: `${formatCount(buyers)} of ${formatCount(group.length)} people`,
      };
    })
    .sort((a, b) => Number(a.unknown) - Number(b.unknown) || b.value - a.value);
}

const tooFew: GridCell = { heat: 0, text: "–", tip: <span className="text-muted-foreground">Fewer than {MIN_PEOPLE} people</span> };

function shareCell(group: Activity[], who: string, product: string, usual: number): GridCell {
  if (group.length < MIN_PEOPLE) return tooFew;
  const share = shareOf(group, ({ units }) => units.has(product));
  return {
    heat: heatOf(share, usual, (share - usual) / Math.sqrt((usual * (1 - usual)) / group.length || 1)),
    text: formatPercent(share),
    tip: (
      <>
        <span className="font-semibold">{formatPercent(share)}</span>{" "}
        <span className="text-muted-foreground">
          of {formatCount(group.length)} {who} bought {product}, against {formatPercent(usual)} of everyone
        </span>
      </>
    ),
  };
}

const bandsIn = (people: Activity[]) => {
  const byAge = groupBy(people, "age");
  return AGE_BANDS.filter((band) => (byAge.get(band)?.length ?? 0) >= MIN_PEOPLE);
};

const productSearch = (product: string) => `?${new URLSearchParams({ product })}`;

function BackLink() {
  return (
    <Link
      to="/payments"
      className="mb-3 -ml-1 inline-flex self-start items-center gap-1 rounded-sm text-sm text-muted-foreground outline-none hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring"
    >
      <ChevronLeft aria-hidden className="size-4" /> Payments
    </Link>
  );
}

function SectionTitle({ title, description, children }: { title: string; description: string; children?: ReactNode }) {
  return (
    <div className="mt-10 mb-4 flex flex-wrap items-end justify-between gap-4">
      <div>
        <h2 className="text-xl font-extrabold tracking-tight [font-stretch:120%]">{title}</h2>
        <p className="mt-1 text-sm text-muted-foreground">{description}</p>
      </div>
      {children}
    </div>
  );
}

function Products({ products, amounts, picked, onPick }: {
  products: Product[];
  /** Payments that don't say what was bought, with who made them. */
  amounts: { cents: number; payments: number; buyers: number };
  picked: string | undefined;
  onPick: () => void;
}) {
  const most = Math.max(1, ...products.map(({ cents }) => cents), amounts.cents);
  const revenue = (cents: number) => (
    <span className="flex items-center justify-end gap-3">
      {formatCents(cents)}
      <span aria-hidden className="h-2 w-28">
        <span className="block h-full rounded-r-[4px] bg-primary" style={{ width: `${(cents / most) * 100}%` }} />
      </span>
    </span>
  );
  return (
    <Card className="shrink-0">
      <CardHeader>
        <CardTitle>Products</CardTitle>
        <CardDescription>Best-selling first. Pick one to see who buys it.</CardDescription>
      </CardHeader>
      <Table>
        <TableHeader>
          <TableRow>
            <TableHead>Product</TableHead>
            <TableHead className="text-right">Price</TableHead>
            <TableHead className="text-right">Sold</TableHead>
            <TableHead className="text-right">Buyers</TableHead>
            <TableHead className="pr-36 text-right">Revenue</TableHead>
            <TableHead>Keenest to buy</TableHead>
          </TableRow>
        </TableHeader>
        <TableBody>
          {products.map(({ name, priceCents, units, cents, buyers, keen: [keen] }) =>
            units === 0 ? (
              <TableRow key={name} className="text-muted-foreground">
                <TableCell className="font-medium">{name}</TableCell>
                <TableCell className="text-right tabular-nums">{priceCents === undefined ? "–" : formatCents(priceCents)}</TableCell>
                <TableCell className="text-right">0</TableCell>
                <TableCell className="text-right">0</TableCell>
                <TableCell />
                <TableCell>Not sold yet</TableCell>
              </TableRow>
            ) : (
              <TableRow key={name} className={cn("group relative hover:bg-accent/50", name === picked && "bg-accent/50")}>
                <TableCell className="font-medium">
                  <Link
                    to={productSearch(name)}
                    aria-current={name === picked}
                    onClick={onPick}
                    className="outline-none group-hover:text-primary after:absolute after:inset-0 focus-visible:after:ring-2 focus-visible:after:ring-ring focus-visible:after:ring-inset"
                  >
                    {name}
                  </Link>
                </TableCell>
                <TableCell className="text-right text-muted-foreground tabular-nums">
                  {priceCents === undefined ? "Off the menu" : formatCents(priceCents)}
                </TableCell>
                <TableCell className="text-right tabular-nums">{formatCount(units)}</TableCell>
                <TableCell className="text-right tabular-nums">{formatCount(buyers.length)}</TableCell>
                <TableCell className="text-right tabular-nums">{revenue(cents)}</TableCell>
                <TableCell>
                  {keen ? (
                    <>
                      {keen.crew.label}{" "}
                      <span className="text-muted-foreground tabular-nums">
                        {formatPercent(keen.value)}, others {formatPercent(keen.others)}
                      </span>
                    </>
                  ) : (
                    <span className="text-muted-foreground">No one in particular</span>
                  )}
                </TableCell>
              </TableRow>
            ),
          )}
          {amounts.payments > 0 && (
            <TableRow className="text-muted-foreground">
              <TableCell colSpan={3} className="whitespace-normal">
                Charged as an amount, without products
              </TableCell>
              <TableCell className="text-right tabular-nums">{formatCount(amounts.buyers)}</TableCell>
              <TableCell className="text-right tabular-nums">{revenue(amounts.cents)}</TableCell>
              <TableCell>{amounts.payments === 1 ? "1 payment" : `${formatCount(amounts.payments)} payments`}</TableCell>
            </TableRow>
          )}
        </TableBody>
      </Table>
    </Card>
  );
}

/** Who likes which product, by age, and when the till rings. */
function Overview({ people, products, onPick }: { people: Activity[]; products: Product[]; onPick: (product: string) => void }) {
  const navigate = useNavigate();
  const sold = products.filter(({ units }) => units > 0);
  const byAge = groupBy(people, "age");
  const usual = new Map(sold.map(({ name, buyers }) => [name, buyers.length / people.length]));
  return (
    <div className={cn("mt-3 grid items-start gap-3", sold.length > 0 && "xl:grid-cols-[3fr_2fr]")}>
      {sold.length > 0 && (
        <ChartCard title="Products by age" description="Which share of everyone at the event bought each product here, by age. Paler where there are too few people to be sure.">
          <HeatGrid
            title="Product"
            compared
            rows={sold.map(({ name }) => ({ key: name, label: name }))}
            columns={bandsIn(people).map((band) => ({ key: band, label: band }))}
            cell={(product, band) => shareCell(byAge.get(band) ?? [], describe({ age: [band] }), product, usual.get(product) ?? 0)}
            onPickRow={onPick}
            onPickColumn={(band) => navigate(insightsUrl({ age: [band] }))}
          />
          <GridLegend compared less="Less than everyone" more="More" />
        </ChartCard>
      )}
      <ChartCard title="Sales by hour" description="Revenue at each hour of the day, over all days.">
        <ColumnChart dense bars={byHour(people, ({ cents }) => cents)} total={sum(people.map(({ cents }) => cents))} format={formatCents} />
      </ChartCard>
    </div>
  );
}

function TopBuyers({ product }: { product: Product }) {
  const most = [...product.buyers].sort(
    (a, b) => b.units.get(product.name)! - a.units.get(product.name)! || a.name.localeCompare(b.name),
  );
  return (
    <ChartCard title="Who buys the most" description="The people who bought the most of it here.">
      <ol className="-my-2 divide-y text-sm">
        {most.slice(0, 8).map(({ id, name, segment, units }) => (
          <li key={id} className="flex items-center justify-between gap-3 py-2">
            <span className="min-w-0 truncate">
              <Link to={`/users/${id}`} className="rounded-sm outline-none hover:text-primary hover:underline focus-visible:ring-2 focus-visible:ring-ring">
                {name}
              </Link>
              <span className="ml-2 text-xs text-muted-foreground">
                {[segment.age, ONE_OF.get(segment.gender)?.toLowerCase(), segment.country !== NOT_GIVEN && segment.country].filter(Boolean).join(", ")}
              </span>
            </span>
            <span className="shrink-0 font-semibold tabular-nums">{formatCount(units.get(product.name)!)}</span>
          </li>
        ))}
      </ol>
    </ChartCard>
  );
}

/** Everything about who buys one product. */
function ProductDetail({ product, people }: { product: Product; people: Activity[] }) {
  const navigate = useNavigate();
  const { name, buyers, units } = product;
  const usual = buyers.length / people.length;
  const lookAt = (dimension: Dimension) => (bar: Bar) => navigate(insightsUrl({ [dimension]: [bar.label], item: [name] }));
  const bars = (dimension: Dimension) => shareBars(people, dimension, name, usual);
  const ages = bars("age").sort((a, b) => [...AGE_BANDS, NOT_GIVEN].indexOf(a.label) - [...AGE_BANDS, NOT_GIVEN].indexOf(b.label));
  const shares = { format: formatPercent, versus: "of everyone" };
  const legend = (
    <div className="mt-4">
      <VersusLegend who="Share who bought it" versus="Everyone" />
    </div>
  );

  const cells = new Map([...groupBy(people, "gender")].map(([gender, group]) => [gender, groupBy(group, "age")]));
  const isEnough = (gender: string, band: string) => (cells.get(gender)?.get(band)?.length ?? 0) >= MIN_PEOPLE;
  const customers = people.filter(({ purchases }) => purchases.length > 0);
  const together = boughtTogether(customers).flatMap(({ items: [a, b], people: both, lift }) => {
    if (a !== name && b !== name) return [];
    const item = a === name ? b : a;
    return [{
      label: item,
      value: both / buyers.length,
      other: shareOf(customers, ({ units }) => units.has(item)),
      note: `${formatCount(both)} people bought both, ${lift.toFixed(1)}× as many as by chance`,
    }];
  });
  together.sort((a, b) => b.value - a.value);

  return (
    <>
      {product.keen.length > 0 ? (
        <Findings
          findings={product.keen.slice(0, 6)}
          versus="everyone else"
          onPick={({ crew }) => navigate(insightsUrl({ ...crew.audience, item: [name] }))}
        />
      ) : (
        <p className="rounded-xl border bg-card p-5 text-sm text-muted-foreground">
          No age, gender or country buys it clearly more often than everyone else. With more buyers, small differences start to show.
        </p>
      )}
      <div className="mt-3 grid items-start gap-3 xl:grid-cols-2">
        <div className="grid gap-3">
          <ChartCard title="By age" description="Which share of the people of each age bought it. Pick one to look at them.">
            <ColumnChart bars={ages} onPick={lookAt("age")} {...shares} />
            {legend}
          </ChartCard>
          <ChartCard title="By country" description={`Which share of the people from each country bought it. Countries with fewer than ${MIN_PEOPLE} people are left out.`}>
            <BarList bars={bars("country")} limit={8} onPick={lookAt("country")} {...shares} />
            {legend}
          </ChartCard>
          <TopBuyers product={product} />
        </div>
        <div className="grid gap-3">
          <ChartCard title="By age and gender" description="Which share of them bought it, compared with everyone. Paler where there are too few people to be sure.">
            <HeatGrid
              title="Age"
              compared
              rows={AGE_BANDS.filter((band) => GENDERS.some((gender) => isEnough(gender, band))).map((band) => ({ key: band, label: band }))}
              columns={GENDERS.filter((gender) => AGE_BANDS.some((band) => isEnough(gender, band))).map((gender) => ({ key: gender, label: gender }))}
              cell={(band, gender) => shareCell(cells.get(gender)?.get(band) ?? [], describe({ age: [band], gender: [gender] }), name, usual)}
              onPickRow={(age) => navigate(insightsUrl({ age: [age], item: [name] }))}
              onPickColumn={(gender) => navigate(insightsUrl({ gender: [gender], item: [name] }))}
            />
            <GridLegend compared less="Less than everyone" more="More" />
          </ChartCard>
          <ChartCard title="By gender" description="Which share of them bought it.">
            <BarList bars={bars("gender")} onPick={lookAt("gender")} {...shares} />
            {legend}
          </ChartCard>
          <ChartCard title="When it sells" description="How many were sold at each hour of the day, over all days.">
            <ColumnChart
              dense
              bars={byHour(buyers, ({ lines }) => sum(lines.filter((line) => line.name === name).map(({ quantity }) => quantity)))}
              total={units}
              format={(count) => `${formatCount(count)} sold`}
            />
          </ChartCard>
          <ChartCard title="What they also buy here" description="Which share of its buyers bought something else at this merchant too.">
            {together.length === 0 ? (
              <p className="text-sm text-muted-foreground">Too few people bought it together with something else.</p>
            ) : (
              <>
                <BarList bars={together} format={formatPercent} versus="of everyone who buys here" limit={8} />
                <div className="mt-4">
                  <VersusLegend who={`Buyers of ${name}`} versus="Everyone who buys here" />
                </div>
              </>
            )}
          </ChartCard>
        </div>
      </div>
    </>
  );
}

function Profile({ merchant, insights }: { merchant: Seller; insights: Insights }) {
  const [params, setParams] = useSearchParams();
  const detail = useRef<HTMLElement>(null);
  const people = useMemo(() => activitiesIn(insights, ALWAYS).map((activity) => buyingAt(merchant.id, activity)), [insights, merchant.id]);
  const products = useMemo(() => productsOf(merchant, people), [merchant, people]);

  const buyers = people.filter(({ purchases }) => purchases.length > 0);
  const payments = buyers.flatMap(({ purchases }) => purchases);
  const revenue = sum(payments.map(({ cents }) => cents));
  const plain = payments.filter(({ lines }) => lines.length === 0);
  const amounts = {
    cents: sum(plain.map(({ cents }) => cents)),
    payments: plain.length,
    buyers: buyers.filter(({ purchases }) => purchases.some(({ lines }) => lines.length === 0)).length,
  };
  const sold = products.filter(({ units }) => units > 0);
  const picked = sold.find(({ name }) => name === params.get("product")) ?? sold[0];
  const visitors = people.filter(({ msAt }) => msAt.has(merchant.placeId));
  const place = merchant.placeId === 0 ? undefined : placeNamer(insights.places)(merchant.placeId);
  const showDetail = () => detail.current?.scrollIntoView({ behavior: "smooth" });

  return (
    <>
      <BackLink />
      <PageHeader title={merchant.name} description={place ? `At ${place}` : "Not at a place on the map"} />
      <Stats>
        <Stat
          label="Revenue"
          value={formatCents(revenue)}
          hint={payments.length === 0 ? "no payments yet" : payments.length === 1 ? "in one payment" : `in ${formatCount(payments.length)} payments`}
        />
        <Stat
          label="Buyers"
          value={formatCount(buyers.length)}
          hint={people.length === 0 ? "nobody has come yet" : `${formatPercent(buyers.length / people.length)} of everyone at the event`}
        />
        <Stat label="Average basket" value={payments.length === 0 ? "–" : formatCents(revenue / payments.length)} hint="per payment" />
        <Stat
          label="Visitors who buy"
          value={visitors.length === 0 ? "–" : formatPercent(shareOf(visitors, ({ purchases }) => purchases.length > 0))}
          hint={place === undefined ? "needs a place on the map" : `of ${formatCount(visitors.length)} who came to ${place}`}
        />
      </Stats>
      {payments.length === 0 ? (
        <Card>
          <EmptyState
            icon={CreditCard}
            title="No sales yet"
            description={
              products.length === 0
                ? "Products are added in the merchant app. Sales show up here once someone pays."
                : `${products.map(({ name }) => name).join(", ")} ${products.length === 1 ? "is" : "are"} on the menu. Sales show up here once someone pays.`
            }
          />
        </Card>
      ) : (
        <>
          {products.length === 0 ? (
            <Card>
              <EmptyState
                icon={Utensils}
                title="No products yet"
                description={`All ${formatCount(amounts.payments)} payments were charged as an amount. Add products in the merchant app to see who buys what.`}
              />
            </Card>
          ) : (
            <Products products={products} amounts={amounts} picked={picked?.name} onPick={showDetail} />
          )}
          <Overview
            people={people}
            products={products}
            onPick={(product) => {
              setParams({ product });
              showDetail();
            }}
          />
          {picked && (
            <section ref={detail} aria-label={picked.name} className="scroll-mt-4">
              <SectionTitle
                title={`Who buys ${picked.name}`}
                description={`${formatCount(picked.buyers.length)} people, ${formatPercent(picked.buyers.length / people.length)} of everyone at the event, bought ${formatCount(picked.units)} here for ${formatCents(picked.cents)}.`}
              >
                <div className="flex gap-2">
                  <Select aria-label="Product" className="min-w-44" value={picked.name} onChange={(e) => setParams({ product: e.target.value })}>
                    {sold.map(({ name }) => (
                      <option key={name}>{name}</option>
                    ))}
                  </Select>
                  <Button asChild variant="outline">
                    <Link to={insightsUrl({ item: [picked.name] })}>
                      Look at its buyers <ArrowRight aria-hidden />
                    </Link>
                  </Button>
                </div>
              </SectionTitle>
              <ProductDetail product={picked} people={people} />
            </section>
          )}
        </>
      )}
    </>
  );
}

export function Merchant() {
  const { id } = useParams();
  const insights = useApi(loadInsights, Subject.MERCHANTS);

  if (insights.status === "loading") {
    return (
      <>
        <BackLink />
        <Loading className="mb-8 h-9">{null}</Loading>
        <StatsSkeleton labels={["Revenue", "Buyers", "Average basket", "Visitors who buy"]} />
        <Card className="py-0">
          <Loading>
            <TableSkeleton columns={["Product", "Price", "Sold", "Buyers", "Revenue", "Keenest to buy"]} />
          </Loading>
        </Card>
      </>
    );
  }
  const merchant = insights.status === "ready" ? insights.data.merchants.find((merchant) => String(merchant.id) === id) : undefined;
  if (insights.status === "ready" && merchant) return <Profile key={id} merchant={merchant} insights={insights.data} />;
  return (
    <>
      <BackLink />
      <Card>
        {insights.status === "error" ? (
          <EmptyState icon={TriangleAlert} title="Couldn't load this merchant" description="The API didn't answer. This page tries again every 30 seconds." />
        ) : (
          <EmptyState icon={Store} title="No such merchant" description="It isn't at this event, or no longer exists." />
        )}
      </Card>
    </>
  );
}
