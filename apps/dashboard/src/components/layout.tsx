import type { ReactNode } from "react";
import { FlaskConical, LogOut, WifiOff } from "lucide-react";
import { Link, NavLink, Outlet, useLocation } from "react-router";
import { EventLogo } from "@/components/brand";
import { EventSwitcher } from "@/components/event-switcher";
import { NewEventButton } from "@/components/new-event";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { logout, type Me } from "@/lib/api";
import { themeOf } from "@/lib/branding";
import { useLiveEvents } from "@/lib/events";
import { useFestivals } from "@/lib/festivals";
import { cn } from "@/lib/utils";

const nav = [
  { to: "/", label: "Overview" },
  { to: "/audience", label: "Audience" },
  { to: "/bracelets", label: "Bracelets" },
  { to: "/groups", label: "Groups" },
  { to: "/payments", label: "Payments" },
];

function ConnectionBadge() {
  const { state } = useLiveEvents();
  switch (state) {
    case "open":
      return (
        <Badge variant="live" title="Updates show up here as they happen.">
          <span className="size-1.5 rounded-full bg-highlight-foreground motion-safe:animate-pulse" />
          Live
        </Badge>
      );
    case "connecting":
      return <Badge variant="secondary">Connecting…</Badge>;
    case "closed":
      return (
        <Badge variant="outline" className="border-destructive text-destructive">
          <WifiOff aria-hidden className="size-3" /> Offline
        </Badge>
      );
  }
}

/** The page scrolls in `main`, a column as tall as what the header leaves, so a Card with a Table in it can shrink to fit. */
export function Layout({ me, demo }: { me: Me; demo: boolean }) {
  const { pathname } = useLocation();
  const { current } = useFestivals();

  return (
    <div style={themeOf(current)} className="flex h-svh flex-col">
      <header className="h-(--header) shrink-0 border-b px-(--gutter)">
        <div className="flex h-14 items-center gap-4">
          <Link to="/" aria-label="Overview" className="shrink-0 rounded-sm outline-none focus-visible:ring-2 focus-visible:ring-ring">
            <EventLogo logo={current.logo} className="h-7 max-w-40" />
          </Link>
          <span aria-hidden className="h-6 w-px shrink-0 rotate-[20deg] bg-input" />
          <EventSwitcher />
          <div className="flex shrink-0 gap-1.5">
            <ConnectionBadge />
            {demo && (
              <Badge variant="outline" title="Everything here is made up, and resets when the API restarts.">
                <FlaskConical aria-hidden className="size-3" /> Demo data
              </Badge>
            )}
          </div>
          <div className="ml-auto flex shrink-0 items-center gap-3">
            <NewEventButton />
            <span title={me.email} className="max-w-56 truncate text-sm text-muted-foreground">
              {me.name || me.email}
            </span>
            <Button variant="ghost" size="icon" className="-mr-2.5" aria-label="Sign out" title="Sign out" onClick={() => void logout()}>
              <LogOut aria-hidden />
            </Button>
          </div>
        </div>
        <nav aria-label="Main" className="-mx-3 flex h-11 text-sm">
          {nav.map(({ to, label }) => (
            <NavLink
              key={to}
              to={to}
              end={to === "/"}
              className={({ isActive }) =>
                cn(
                  "group relative flex items-center text-muted-foreground outline-none transition-colors hover:text-foreground",
                  (isActive || (to === "/" && pathname === "/map")) &&
                    "text-foreground after:absolute after:inset-x-3 after:bottom-0 after:h-0.5 after:bg-highlight",
                )
              }
            >
              <span className="rounded-md px-3 py-1.5 transition-colors group-hover:bg-accent group-focus-visible:ring-2 group-focus-visible:ring-ring">
                {label}
              </span>
            </NavLink>
          ))}
        </nav>
      </header>
      <main key={`${current.id}${pathname}`} className="flex min-h-0 flex-1 flex-col overflow-y-auto px-(--gutter) py-8">
        <Outlet />
      </main>
    </div>
  );
}

export function PageHeader({ title, description, children }: { title: string; description?: string; children?: ReactNode }) {
  return (
    <header className="mb-6 flex flex-wrap items-end justify-between gap-4">
      <div>
        <h1 className="text-2xl font-bold tracking-tight [font-stretch:112%]">{title}</h1>
        {description && <p className="mt-1 text-sm text-muted-foreground">{description}</p>}
      </div>
      {children}
    </header>
  );
}
