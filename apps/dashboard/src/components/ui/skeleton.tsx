import type { ReactNode } from "react";
import { cn } from "@/lib/utils";

/** Stands in for something that is loading. Give it that thing's size, and put it in a `Loading`. */
export function Skeleton({ className }: { className?: string }) {
  return <span aria-hidden data-slot="skeleton" className={cn("skeleton block rounded-md bg-foreground/10", className)} />;
}

/** Screen readers hear that its skeletons are something that is loading. */
export function Loading({ className, children }: { className?: string; children: ReactNode }) {
  return (
    <div role="status" className={cn("relative", className)}>
      <span className="sr-only">Loading…</span>
      {children}
    </div>
  );
}
