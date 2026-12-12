import { useId, useState } from "react";
import { ChevronDown } from "lucide-react";
import type { PlaceKind } from "@evd/sdk";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { iconOf, searchIcons } from "@/lib/place-icons";
import { cn } from "@/lib/utils";

/** `icon` is undefined while the place uses the usual icon of its kind. */
export function IconPicker({ kind, icon, onChange }: {
  kind: PlaceKind;
  icon: string | undefined;
  onChange: (icon: string | undefined) => void;
}) {
  const id = useId();
  const [open, setOpen] = useState(false);
  const [query, setQuery] = useState("");
  const current = iconOf({ kind, icon });
  const found = searchIcons(query);

  function pick(next: string | undefined) {
    onChange(next);
    setOpen(false);
    setQuery("");
  }

  return (
    <div className="flex flex-col gap-1.5 text-sm">
      <span id={`${id}-label`}>Icon</span>
      <button
        type="button"
        id={`${id}-button`}
        aria-labelledby={`${id}-label ${id}-button`}
        aria-expanded={open}
        aria-controls={`${id}-panel`}
        className="flex h-9 items-center gap-2 rounded-md border border-input px-3 text-left outline-none hover:bg-accent focus-visible:ring-2 focus-visible:ring-ring"
        onClick={() => setOpen(!open)}
      >
        <current.Icon aria-hidden className="size-4" />
        {current.label}
        {!icon && <span className="text-xs text-muted-foreground">follows the type</span>}
        <ChevronDown aria-hidden className={cn("ml-auto size-4 text-muted-foreground", open && "rotate-180")} />
      </button>
      {open && (
        <div id={`${id}-panel`} className="flex flex-col gap-2 rounded-md border p-2">
          <Input
            autoFocus
            type="search"
            aria-label="Search icons"
            placeholder="Search icons"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Escape") {
                e.preventDefault();
                setOpen(false);
              }
              if (e.key === "Enter") {
                e.preventDefault();
                if (query.trim() && found[0]) pick(found[0].name);
              }
            }}
          />
          {found.length === 0 ? (
            <p className="px-1 py-2 text-xs text-muted-foreground">No icon for “{query.trim()}”. Try another word.</p>
          ) : (
            <ul className="grid max-h-44 grid-cols-[repeat(auto-fill,minmax(2.25rem,1fr))] gap-1 overflow-y-auto p-0.5">
              {found.map(({ name, label, Icon }) => (
                <li key={name}>
                  <button
                    type="button"
                    aria-label={label}
                    aria-pressed={current.name === name}
                    title={label}
                    className={cn(
                      "grid h-9 w-full place-items-center rounded-md outline-none hover:bg-accent focus-visible:ring-2 focus-visible:ring-ring",
                      current.name === name && "bg-primary text-primary-foreground hover:bg-primary",
                    )}
                    onClick={() => pick(name)}
                  >
                    <Icon aria-hidden className="size-4" />
                  </button>
                </li>
              ))}
            </ul>
          )}
          {icon && (
            <Button type="button" variant="ghost" size="sm" className="self-start" onClick={() => pick(undefined)}>
              Use the type's icon
            </Button>
          )}
        </div>
      )}
    </div>
  );
}
