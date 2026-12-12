import { useId, useState } from "react";
import { ChevronDown } from "lucide-react";
import { Input } from "@/components/ui/input";
import { cn } from "@/lib/utils";

export interface Option {
  value: string;
  label: string;
  /** Goes to the right of it. */
  count?: number;
}

/** With more options than this, they can be searched. */
const FEW = 10;

/** A button that says what is chosen, with a checkbox for every option under it. */
export function MultiSelect({ label, options, chosen, onChange }: {
  label: string;
  options: Option[];
  chosen: string[];
  onChange: (chosen: string[]) => void;
}) {
  const id = useId();
  const [query, setQuery] = useState("");
  const gone = chosen.filter((value) => options.every((option) => option.value !== value)).map((value) => ({ value, label: value, count: 0 }));
  const all = [...options, ...gone];
  const needle = query.trim().toLowerCase();
  const found = all.filter((option) => option.label.toLowerCase().includes(needle));
  const first = all.find(({ value }) => value === chosen[0]);
  return (
    <>
      <button
        type="button"
        popoverTarget={id}
        className={cn(
          "flex h-9 max-w-56 items-center gap-1.5 rounded-md border border-input bg-card pr-2 pl-3 text-sm whitespace-nowrap outline-none transition-colors hover:bg-accent focus-visible:border-ring focus-visible:ring-1 focus-visible:ring-ring",
          first && "border-primary bg-primary/15",
        )}
      >
        <span className={cn(first && "sr-only")}>{label}</span>
        {first && <span className="truncate font-medium">{first.label}</span>}
        {chosen.length > 1 && <span className="text-muted-foreground">+{chosen.length - 1}</span>}
        <ChevronDown aria-hidden className="size-4 shrink-0 text-muted-foreground" />
      </button>
      <div
        id={id}
        popover="auto"
        role="group"
        aria-label={label}
        className="inset-auto m-0 mt-1.5 min-w-60 origin-top-left rounded-lg border bg-popover p-1 text-sm text-popover-foreground shadow-lg [position-area:bottom_span-right] [position-try-fallbacks:flip-inline] animate-in fade-in zoom-in-95 duration-150"
      >
        {all.length > FEW && (
          <div className="p-1.5">
            <Input type="search" aria-label={`Search ${label}`} placeholder="Search" value={query} onChange={(e) => setQuery(e.target.value)} />
          </div>
        )}
        <ul className="max-h-80 overflow-y-auto">
          {found.map(({ value, label, count }) => (
            <li key={value}>
              <label className="flex cursor-pointer items-center gap-3 rounded-md px-3 py-1.5 hover:bg-accent has-focus-visible:ring-2 has-focus-visible:ring-ring has-focus-visible:ring-inset">
                <input
                  type="checkbox"
                  className="size-4 shrink-0 accent-primary outline-none"
                  checked={chosen.includes(value)}
                  onChange={(e) => onChange(e.target.checked ? [...chosen, value] : chosen.filter((other) => other !== value))}
                />
                <span className="mr-auto">{label}</span>
                {count !== undefined && <span className="text-xs text-muted-foreground tabular-nums">{count.toLocaleString("en")}</span>}
              </label>
            </li>
          ))}
          {found.length === 0 && <li className="px-3 py-1.5 text-muted-foreground">Nothing found</li>}
        </ul>
      </div>
    </>
  );
}
