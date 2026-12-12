import { useId, useState } from "react";
import { Check, ChevronsUpDown, Plus } from "lucide-react";
import type { Festival } from "@evd/sdk";
import { EventLogo, Wordmark } from "@/components/brand";
import { NewEventDialog } from "@/components/new-event-dialog";
import { Menu, MenuItem } from "@/components/ui/menu";
import { themeOf } from "@/lib/branding";
import { useFestivals } from "@/lib/festivals";
import { datesOf, formatDays } from "@/lib/period";

function DaysOf({ festival }: { festival: Festival }) {
  const dates = datesOf(festival.period);
  return dates && <span className="text-xs font-normal text-muted-foreground tabular-nums">{formatDays(dates)}</span>;
}

export function EventSwitcher() {
  const { all, current, switchTo } = useFestivals();
  const menu = useId();
  const [creating, setCreating] = useState(false);

  return (
    <>
      <button
        type="button"
        popoverTarget={menu}
        title="Switch event"
        className="-mx-2 flex min-w-0 items-center gap-2 rounded-md px-2 py-1.5 outline-none transition-colors hover:bg-accent focus-visible:ring-2 focus-visible:ring-ring"
      >
        <span className="sr-only">Event:</span>
        <Wordmark name={current.name} className="max-w-96 truncate text-base leading-normal" />
        <ChevronsUpDown aria-hidden className="size-4 shrink-0 text-muted-foreground" />
      </button>
      <Menu id={menu} label="Events">
        {all.map((festival) => (
          <li key={festival.id} style={themeOf(festival)}>
            <MenuItem
              aria-current={festival.id === current.id || undefined}
              className="text-muted-foreground hover:text-foreground aria-[current]:font-medium aria-[current]:text-foreground"
              onSelect={() => switchTo(festival)}
            >
              <EventLogo logo={festival.logo} className="h-5! w-12!" />
              <span className="flex flex-col">
                {festival.name}
                <DaysOf festival={festival} />
              </span>
              <Check aria-hidden className="invisible ml-auto text-highlight group-aria-[current]:visible" />
            </MenuItem>
          </li>
        ))}
        <li role="separator" className="-mx-1 my-1 border-t" />
        <li>
          <MenuItem onSelect={() => setCreating(true)}>
            <Plus aria-hidden className="w-12!" /> Create new event
          </MenuItem>
        </li>
      </Menu>
      {creating && <NewEventDialog onClose={() => setCreating(false)} />}
    </>
  );
}
