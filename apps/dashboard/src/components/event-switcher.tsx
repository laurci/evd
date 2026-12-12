import { useId } from "react";
import { Check, ChevronsUpDown } from "lucide-react";
import { EventLogo, Wordmark } from "@/components/brand";
import { themeOf } from "@/lib/branding";
import { useFestivals } from "@/lib/festivals";

export function EventSwitcher() {
  const { all, current, switchTo } = useFestivals();
  const menu = useId();

  return (
    <>
      <button
        type="button"
        popoverTarget={menu}
        title="Switch event"
        className="-mx-2 flex min-w-0 items-center gap-2 rounded-md px-2 py-1.5 outline-none hover:bg-accent focus-visible:ring-2 focus-visible:ring-ring"
      >
        <span className="sr-only">Event:</span>
        <Wordmark name={current.name} className="max-w-96 truncate text-base leading-normal" />
        <ChevronsUpDown aria-hidden className="size-4 shrink-0 text-muted-foreground" />
      </button>
      <ul
        id={menu}
        popover="auto"
        aria-label="Events"
        className="inset-auto m-0 mt-1.5 max-h-96 min-w-64 overflow-y-auto rounded-lg border bg-popover p-1 text-sm text-popover-foreground shadow-lg [position-area:bottom_span-right]"
      >
        {all.map((festival) => (
          <li key={festival.id} style={themeOf(festival)}>
            <button
              type="button"
              popoverTarget={menu}
              popoverTargetAction="hide"
              aria-current={festival.id === current.id || undefined}
              className="group flex w-full items-center gap-3 rounded-md px-3 py-2 text-left text-muted-foreground outline-none hover:bg-accent hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-inset aria-[current]:font-medium aria-[current]:text-foreground"
              onClick={() => switchTo(festival)}
            >
              <EventLogo logo={festival.logo} className="h-5 w-12 shrink-0" />
              {festival.name}
              <Check aria-hidden className="invisible ml-auto size-4 shrink-0 text-highlight group-aria-[current]:visible" />
            </button>
          </li>
        ))}
      </ul>
    </>
  );
}
