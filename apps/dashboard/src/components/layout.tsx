import { NavLink, Outlet } from "react-router";
import { Activity, CreditCard, LogOut, Map, Users, Watch } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Badge } from "@/components/ui/badge";
import { logout, type Me } from "@/lib/api";
import { useLiveEvents } from "@/lib/events";
import { cn } from "@/lib/utils";

const nav = [
  { to: "/", label: "Overview", icon: Activity },
  { to: "/map", label: "Map", icon: Map },
  { to: "/bracelets", label: "Bracelets", icon: Watch },
  { to: "/groups", label: "Groups", icon: Users },
  { to: "/payments", label: "Payments", icon: CreditCard },
];

const stateLabel = { connecting: "connecting", open: "live", closed: "offline" } as const;

export function Layout({ me }: { me: Me }) {
  const { state } = useLiveEvents();
  return (
    <div className="grid min-h-svh grid-cols-[15rem_1fr]">
      <aside className="flex flex-col border-r bg-card/40 px-4 py-6">
        <div className="px-2">
          <div className="font-mono text-[11px] uppercase tracking-[0.3em] text-muted-foreground">evd</div>
          <div className="mt-1 text-lg font-black uppercase leading-tight tracking-tight">
            Mountain
            <br />
            <span className="text-primary">Please</span>
          </div>
        </div>
        <nav className="mt-8 flex flex-col gap-1">
          {nav.map(({ to, label, icon: Icon }) => (
            <NavLink
              key={to}
              to={to}
              end={to === "/"}
              className={({ isActive }) =>
                cn(
                  "flex items-center gap-3 rounded-md px-2 py-2 text-sm text-muted-foreground transition-colors hover:bg-accent hover:text-foreground",
                  isActive && "bg-accent text-foreground",
                )
              }
            >
              <Icon className="size-4" />
              {label}
            </NavLink>
          ))}
        </nav>
        <div className="mt-auto flex flex-col gap-3 px-2">
          <Badge variant={state === "open" ? "default" : "secondary"} className="w-fit font-mono">
            <span className={cn("size-1.5 rounded-full", state === "open" ? "bg-primary-foreground animate-pulse" : "bg-muted-foreground")} />
            {stateLabel[state]}
          </Badge>
          <div className="truncate text-xs text-muted-foreground" title={me.email}>
            {me.name || me.email}
          </div>
          <Button variant="ghost" size="sm" className="justify-start px-0" onClick={() => void logout()}>
            <LogOut /> Sign out
          </Button>
        </div>
      </aside>
      <main className="min-w-0 px-8 py-8">
        <Outlet />
      </main>
    </div>
  );
}

export function PageHeader({ title, description }: { title: string; description?: string }) {
  return (
    <header className="mb-6">
      <h1 className="text-2xl font-bold tracking-tight">{title}</h1>
      {description && <p className="mt-1 text-sm text-muted-foreground">{description}</p>}
    </header>
  );
}
