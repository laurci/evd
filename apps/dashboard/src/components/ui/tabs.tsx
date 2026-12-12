import type { ReactNode } from "react";
import { cn } from "@/lib/utils";

/** The panel below goes in an element with the role "tabpanel". */
export function Tabs<T extends string>({ label, tabs, selected, onSelect, className }: {
  label: string;
  tabs: readonly { value: T; label: ReactNode }[];
  selected: T;
  onSelect: (value: T) => void;
  className?: string;
}) {
  return (
    <div role="tablist" aria-label={label} className={cn("flex shrink-0 gap-1 border-b", className)}>
      {tabs.map(({ value, label }) => (
        <button
          key={value}
          type="button"
          role="tab"
          aria-selected={value === selected}
          className={cn(
            "-mb-px border-b-2 border-transparent px-3 pb-2.5 text-sm text-muted-foreground outline-none transition-colors hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring",
            value === selected && "border-primary font-medium text-foreground",
          )}
          onClick={() => onSelect(value)}
        >
          {label}
        </button>
      ))}
    </div>
  );
}
