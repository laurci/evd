import type { ComponentProps, ReactNode } from "react";
import { cn } from "@/lib/utils";

/** Opens under the button that has `id` as its `popoverTarget`. */
export function Menu({ id, label, align = "start", children }: { id: string; label: string; align?: "start" | "end"; children: ReactNode }) {
  return (
    <ul
      id={id}
      popover="auto"
      aria-label={label}
      className={cn(
        "inset-auto m-0 mt-1.5 max-h-96 overflow-y-auto rounded-lg border bg-popover p-1 text-sm text-popover-foreground shadow-lg animate-in fade-in zoom-in-95 duration-150",
        align === "start" ? "min-w-64 origin-top-left [position-area:bottom_span-right]" : "min-w-52 origin-top-right [position-area:bottom_span-left]",
      )}
    >
      {children}
    </ul>
  );
}

/** Closes the menu first, so that focus is back on its button when `onSelect` opens something else. */
export function MenuItem({ className, onSelect, ...props }: { onSelect: () => void } & Omit<ComponentProps<"button">, "onSelect">) {
  return (
    <button
      type="button"
      className={cn(
        "group flex w-full items-center gap-3 rounded-md px-3 py-2 text-left outline-none transition-colors hover:bg-accent focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-inset [&>svg]:size-4 [&>svg]:shrink-0",
        className,
      )}
      onClick={(e) => {
        e.currentTarget.closest<HTMLElement>("[popover]")?.hidePopover();
        onSelect();
      }}
      {...props}
    />
  );
}
