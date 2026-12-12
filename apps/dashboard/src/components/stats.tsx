import type { ReactNode } from "react";
import { Rolling } from "@/components/ui/rolling";
import { Skeleton } from "@/components/ui/skeleton";
import { cn } from "@/lib/utils";

/** A page's figures, side by side on the page itself. */
export function Stats({ className, children }: { className?: string; children: ReactNode }) {
  return <dl className={cn("mb-8 grid shrink-0 grid-cols-4", className)}>{children}</dl>;
}

/** In a line of text, without changing its height. */
function Pending({ className }: { className: string }) {
  return (
    <span className="relative flex h-[1lh] items-center">
      <span className="sr-only">Loading…</span>
      <Skeleton className={className} />
    </span>
  );
}

/** `value` and `hint` are undefined while they load. */
export function Stat({ label, value, hint }: { label: string; value: string | undefined; hint: string | undefined }) {
  return (
    <div className="flex min-w-0 flex-col border-l px-6 first:border-l-0 first:pl-0">
      <dt className="text-sm text-muted-foreground">{label}</dt>
      <dd className="mt-2 truncate text-4xl leading-tight font-extrabold tracking-tight [font-stretch:120%]">
        {value === undefined ? <Pending className="h-8 w-20" /> : <Rolling text={value} />}
      </dd>
      <dd className="mt-1 text-xs text-muted-foreground">{hint ?? <Pending className="h-3 w-24" />}</dd>
    </div>
  );
}
