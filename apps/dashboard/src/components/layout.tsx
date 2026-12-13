import type { ReactNode } from "react";
import { ChevronLeft, FlaskConical, LogOut, WifiOff } from "lucide-react";
import { Link, NavLink, Outlet, useLocation } from "react-router";
import { EventLogo } from "@/components/brand";
import { EventSwitcher } from "@/components/event-switcher";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Loading, Skeleton } from "@/components/ui/skeleton";
import { logout, type Me } from "@/lib/api";
import { themeOf } from "@/lib/branding";
import { useLiveEvents } from "@/lib/events";
import { useFestivals } from "@/lib/festivals";
import { cn } from "@/lib/utils";

const nav = [
  { to: "/", label: "Overview" },
  { to: "/audience", label: "Audience" },
  { to: "/insights", label: "Insights" },
  { to: "/users", label: "Users" },
  { to: "/groups", label: "Groups" },
  { to: "/schedule", label: "Schedule" },
  { to: "/media", label: "Media" },
  { to: "/payments", label: "Payments" },
  { to: "/settings", label: "Settings" },
];

function ConnectionBadge() {
  const { state, changedAt } = useLiveEvents();
  switch (state) {
    case "open":
      return (
        <Badge variant="live" title="Updates show up here as they happen.">
          <span className="relative size-1.5 rounded-full bg-highlight-foreground">
            <span key={changedAt} className="absolute inset-0 animate-[ping_0.8s_ease-out_both] rounded-full bg-highlight-foreground" />
          </span>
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
/** With `demo`, the events are made up too. */
export function Layout({ me, demo }: { me: Me; demo: boolean }) {
  const { pathname } = useLocation();
  const { current, crowd } = useFestivals();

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
            {(demo || crowd.demo) && (
              <Badge variant="outline" title="The people, visits and payments here are made up, and reset when the API restarts.">
                <FlaskConical aria-hidden className="size-3" /> Demo data
              </Badge>
            )}
          </div>
          <div className="ml-auto flex shrink-0 items-center gap-3">
            <span title={me.email} className="max-w-56 truncate text-sm text-muted-foreground">
              {me.name || me.email}
            </span>
            <Button variant="ghost" size="icon" className="-mr-2.5" aria-label="Sign out" title="Sign out" onClick={() => void logout()}>
              <LogOut aria-hidden />
            </Button>
          </div>
        </div>
        <nav
          aria-label="Main"
          className="relative -mx-3 flex h-11 text-sm after:absolute after:right-[calc(anchor(right)+0.75rem)] after:bottom-0 after:left-[calc(anchor(left)+0.75rem)] after:h-0.5 after:bg-highlight after:transition-[left,right] after:duration-300 after:ease-(--ease-out-soft) after:[position-anchor:--current-tab]"
        >
          {nav.map(({ to, label }) => (
            <NavLink
              key={to}
              to={to}
              end={to === "/"}
              className={({ isActive }) =>
                cn(
                  "group flex items-center text-muted-foreground outline-none transition-colors hover:text-foreground",
                  (isActive || (to === "/" && pathname === "/history")) && "text-foreground [anchor-name:--current-tab]",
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
      <main
        key={`${current.id}${pathname}`}
        className="flex min-h-0 flex-1 flex-col overflow-y-auto px-(--gutter) py-8 animate-in fade-in duration-200"
      >
        <Outlet />
      </main>
    </div>
  );
}

/** The header, for until it's known who this is and which events there are. */
export function LayoutSkeleton() {
  return (
    <Loading className="h-(--header) border-b px-(--gutter)">
      <div className="flex h-14 items-center gap-4">
        <Skeleton className="h-7 w-20" />
        <Skeleton className="h-5 w-44" />
        <Skeleton className="ml-auto h-4 w-24" />
      </div>
      <div className="flex h-11 items-center gap-6">
        {nav.map(({ to }) => (
          <Skeleton key={to} className="h-4 w-16" />
        ))}
      </div>
    </Loading>
  );
}

/** Goes above the header of a page that another one leads to. */
export function BackLink({ to, children }: { to: string; children: ReactNode }) {
  return (
    <Link
      to={to}
      className="mb-3 -ml-1 inline-flex items-center gap-1 self-start rounded-sm text-sm text-muted-foreground outline-none hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring"
    >
      <ChevronLeft aria-hidden className="size-4" /> {children}
    </Link>
  );
}

export function PageHeader({ title, description, picture, children }: {
  title: string;
  description?: string;
  /** Goes left of the title. */
  picture?: ReactNode;
  children?: ReactNode;
}) {
  return (
    <header className="mb-8 flex shrink-0 flex-wrap items-end justify-between gap-4">
      <div className="flex items-center gap-5">
        {picture}
        <div>
          <h1 className="text-3xl font-extrabold tracking-tight [font-stretch:125%]">{title}</h1>
          {description && <p className="mt-1 text-sm text-muted-foreground">{description}</p>}
        </div>
      </div>
      {children}
    </header>
  );
}
