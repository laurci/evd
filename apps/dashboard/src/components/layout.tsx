import type { ReactNode } from "react";
import { NavLink, Outlet, useLocation } from "react-router";
import { Activity, ChartColumn, CreditCard, FlaskConical, LogOut, Map, Users, Watch, WifiOff } from "lucide-react";
import type { InstallationSettings } from "@evd/sdk";
import { Ridge, Wordmark } from "@/components/brand";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { logout, type Me } from "@/lib/api";
import { useLiveEvents } from "@/lib/events";
import { cn } from "@/lib/utils";

const nav = [
  { to: "/", label: "Overview", icon: Activity },
  { to: "/map", label: "Map", icon: Map },
  { to: "/audience", label: "Audience", icon: ChartColumn },
  { to: "/bracelets", label: "Bracelets", icon: Watch },
  { to: "/groups", label: "Groups", icon: Users },
  { to: "/payments", label: "Payments", icon: CreditCard },
];

function ConnectionBadge() {
  const { state } = useLiveEvents();
  switch (state) {
    case "open":
      return (
        <Badge variant="live">
          <span className="size-1.5 rounded-full bg-highlight-foreground motion-safe:animate-pulse" />
          Live
        </Badge>
      );
    case "connecting":
      return <Badge variant="secondary">Connecting…</Badge>;
    case "closed":
      return (
        <Badge variant="outline" className="border-destructive text-destructive">
          <WifiOff className="size-3" /> Offline
        </Badge>
      );
  }
}

/**
 * The page scrolls in `main`, a column as tall as the window, so a Card with a Table in it can shrink to fit.
 * Sidebar from `md` up; below that the same nav is a scrolling row under the wordmark.
 */
export function Layout({ me, settings }: { me: Me; settings: InstallationSettings }) {
  const { pathname } = useLocation();
  return (
    <div className="min-h-svh md:grid md:grid-cols-[14rem_1fr]">
      <aside className="sticky top-0 z-20 flex flex-col border-b bg-sidebar md:h-svh md:border-r md:border-b-0 md:p-4">
        <div className="flex items-center justify-between gap-4 px-4 pt-3 md:block md:px-2 md:pt-2">
          <Ridge className="hidden h-9 md:mb-3 md:block" />
          <Wordmark name={settings.festivalName} className="min-w-0 text-base md:text-2xl" />
          <div className="flex shrink-0 flex-wrap gap-1.5 md:mt-4">
            <ConnectionBadge />
            {settings.demo && (
              <Badge variant="outline" title="Everything here is made up, and resets when the API restarts.">
                <FlaskConical aria-hidden className="size-3" /> Demo data
              </Badge>
            )}
          </div>
        </div>
        <nav aria-label="Main" className="flex gap-1 overflow-x-auto [scrollbar-width:none] px-2 py-2 md:mt-5 md:flex-col md:p-0">
          {nav.map(({ to, label, icon: Icon }) => (
            <NavLink
              key={to}
              to={to}
              end={to === "/"}
              className={({ isActive }) =>
                cn(
                  "relative flex shrink-0 items-center gap-2 rounded-md px-3 py-2 text-sm text-muted-foreground outline-none transition-colors hover:bg-accent hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring",
                  isActive &&
                    "bg-secondary font-medium text-foreground before:absolute before:inset-x-3 before:bottom-0 before:h-0.5 before:rounded-full before:bg-highlight md:before:inset-x-auto md:before:inset-y-2 md:before:left-0 md:before:h-auto md:before:w-0.5",
                )
              }
            >
              <Icon aria-hidden className="size-4" />
              {label}
            </NavLink>
          ))}
        </nav>
        <div className="mt-auto hidden items-center justify-between gap-2 border-t pt-3 pl-2 md:flex">
          <div className="min-w-0 text-sm">
            <div className="truncate">{me.name || me.email}</div>
            {me.name && <div className="truncate text-xs text-muted-foreground">{me.email}</div>}
          </div>
          <Button variant="ghost" size="icon" aria-label="Sign out" title="Sign out" onClick={() => void logout()}>
            <LogOut />
          </Button>
        </div>
      </aside>
      <main
        key={pathname}
        className="flex min-w-0 flex-col px-4 py-6 md:h-svh md:overflow-y-auto md:px-[max(2rem,calc((100%-96rem)/2))] md:py-8"
      >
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
