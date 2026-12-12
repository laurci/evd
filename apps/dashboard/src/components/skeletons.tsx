import { widthInWindow } from "@/components/festival-map";
import { Stat, Stats } from "@/components/stats";
import { Skeleton } from "@/components/ui/skeleton";
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { aspectOf } from "@/lib/festival-map";
import { cn } from "@/lib/utils";

const TEXT_WIDTHS = ["w-32", "w-24", "w-36", "w-28", "w-40"];
const BAR_WIDTHS = ["w-full", "w-3/4", "w-3/5", "w-1/2", "w-2/5", "w-1/3", "w-1/4", "w-1/5"];
const COLUMN_HEIGHTS = ["h-1/4", "h-3/4", "h-5/6", "h-1/2", "h-2/5", "h-1/4", "h-1/6", "h-1/3"];

const textWidth = (i: number) => TEXT_WIDTHS[i % TEXT_WIDTHS.length];

export function StatsSkeleton({ labels }: { labels: string[] }) {
  return (
    <Stats>
      {labels.map((label) => (
        <Stat key={label} label={label} value={undefined} hint={undefined} />
      ))}
    </Stats>
  );
}

/** Put it in a Card, like the table itself. */
export function TableSkeleton({ columns, rows = 8 }: { columns: string[]; rows?: number }) {
  return (
    <Table>
      <TableHeader>
        <TableRow>
          {columns.map((column) => (
            <TableHead key={column}>{column}</TableHead>
          ))}
        </TableRow>
      </TableHeader>
      <TableBody>
        {Array.from({ length: rows }, (_, row) => (
          <TableRow key={row}>
            {columns.map((column, i) => (
              <TableCell key={column}>
                <span className="flex h-5 items-center">
                  <Skeleton className={cn("h-3.5", textWidth(row + i * 2))} />
                </span>
              </TableCell>
            ))}
          </TableRow>
        ))}
      </TableBody>
    </Table>
  );
}

export function BarListSkeleton({ rows = BAR_WIDTHS.length }: { rows?: number }) {
  return (
    <div className="grid gap-1">
      {BAR_WIDTHS.slice(0, rows).map((width, i) => (
        <div key={width} className="grid h-7 grid-cols-[8rem_1fr_2rem] items-center gap-x-3">
          <Skeleton className={cn("h-3.5 max-w-full", textWidth(i))} />
          <Skeleton className={cn("h-3 rounded-l-none rounded-r-[4px]", width)} />
          <Skeleton className="h-3.5" />
        </div>
      ))}
    </div>
  );
}

export function ColumnChartSkeleton() {
  return (
    <div className="flex h-60 items-end gap-1.5 pb-8">
      {COLUMN_HEIGHTS.map((height, i) => (
        <Skeleton key={i} className={cn("flex-1 rounded-b-none", height)} />
      ))}
    </div>
  );
}

export function FiltersSkeleton() {
  return (
    <>
      <Skeleton className="h-9 w-28" />
      <Skeleton className="h-9 w-32" />
      <Skeleton className="h-9 w-36" />
    </>
  );
}

/** As big as a map without an image. */
export function MapSkeleton({ around = "21rem", aspect = aspectOf(null) }: { around?: string; aspect?: number }) {
  return (
    <div className="mx-auto" style={{ aspectRatio: aspect, width: `min(100%, ${widthInWindow(aspect, around)})` }}>
      <Skeleton className="size-full" />
    </div>
  );
}
