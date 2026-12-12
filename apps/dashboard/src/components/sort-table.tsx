import { useState, type ReactNode } from "react";
import { ArrowDown, ArrowUp } from "lucide-react";
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { cn } from "@/lib/utils";

export interface Column<T> {
  label: string;
  /** What it's sorted by. Undefined comes last. */
  by: (row: T) => string | number | undefined;
  show: (row: T) => ReactNode;
  /** Numbers go to the right, and start with the highest. */
  numeric?: boolean;
}

/** Goes in a Card. Sorted by the first numeric column until someone picks another. */
export function SortTable<T>({ columns, rows, keyOf, limit = Infinity }: {
  columns: Column<T>[];
  rows: T[];
  keyOf: (row: T) => string | number;
  /** How many rows to draw at most. */
  limit?: number;
}) {
  const [sorting, setSorting] = useState(() => ({ at: Math.max(0, columns.findIndex(({ numeric }) => numeric)), descending: true }));
  const { by } = columns[sorting.at]!;
  const sorted = [...rows].sort((a, b) => {
    const [x, y] = [by(a), by(b)];
    if (x === undefined || y === undefined) return Number(x === undefined) - Number(y === undefined);
    const order = typeof x === "number" && typeof y === "number" ? x - y : String(x).localeCompare(String(y));
    return sorting.descending ? -order : order;
  });
  return (
    <Table>
      <TableHeader>
        <TableRow>
          {columns.map(({ label, numeric }, at) => {
            const isSorted = at === sorting.at;
            const Arrow = isSorted && sorting.descending ? ArrowDown : ArrowUp;
            return (
              <TableHead key={label} aria-sort={isSorted ? (sorting.descending ? "descending" : "ascending") : undefined} className={cn(numeric && "text-right")}>
                <button
                  type="button"
                  className={cn(
                    "group -mx-2 inline-flex items-center gap-1 rounded-sm px-2 py-1 outline-none transition-colors hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring",
                    isSorted && "text-foreground",
                    numeric && "flex-row-reverse",
                  )}
                  onClick={() => setSorting({ at, descending: isSorted ? !sorting.descending : Boolean(numeric) })}
                >
                  {label}
                  <Arrow aria-hidden className={cn("size-3.5 transition-opacity", !isSorted && "opacity-0 group-hover:opacity-60")} />
                </button>
              </TableHead>
            );
          })}
        </TableRow>
      </TableHeader>
      <TableBody>
        {sorted.slice(0, limit).map((row) => (
          <TableRow key={keyOf(row)} className="hover:bg-accent/50">
            {columns.map(({ label, numeric, show }) => (
              <TableCell key={label} className={cn(numeric && "text-right tabular-nums")}>
                {show(row)}
              </TableCell>
            ))}
          </TableRow>
        ))}
      </TableBody>
    </Table>
  );
}
