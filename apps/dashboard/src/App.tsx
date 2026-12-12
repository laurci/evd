import { useEffect, useState } from "react";
import { CreditCard } from "lucide-react";
import { BrowserRouter, Route, Routes } from "react-router";
import type { InstallationSettings } from "@evd/sdk";
import { Layout } from "@/components/layout";
import { api, fetchMe, login, type Me } from "@/lib/api";
import { LiveEventsProvider } from "@/lib/events";
import { Audience } from "@/pages/audience";
import { Bracelets } from "@/pages/bracelets";
import { Groups } from "@/pages/groups";
import { CrowdMap } from "@/pages/map";
import { Overview } from "@/pages/overview";
import { Person } from "@/pages/person";
import { Placeholder } from "@/pages/placeholder";

type Session =
  | { status: "loading" }
  | { status: "ready"; me: Me; settings: InstallationSettings }
  | { status: "error"; message: string };

async function start(): Promise<Session> {
  const me = await fetchMe();
  if (!me) {
    login();
    return { status: "loading" };
  }
  const settings = await api.installation.settings({});
  document.title = `${settings.festivalName} · evd`;
  return { status: "ready", me, settings };
}

export function App() {
  const [session, setSession] = useState<Session>({ status: "loading" });

  useEffect(() => {
    start().then(setSession, (e: unknown) => setSession({ status: "error", message: String(e) }));
  }, []);

  switch (session.status) {
    case "loading":
      return <div className="grid min-h-svh place-items-center text-sm text-muted-foreground">Signing in…</div>;
    case "error":
      return <div className="grid min-h-svh place-items-center text-sm text-destructive">{session.message}</div>;
    case "ready":
      return (
        <LiveEventsProvider>
          <BrowserRouter>
            <Routes>
              <Route element={<Layout me={session.me} settings={session.settings} />}>
                <Route index element={<Overview />} />
                <Route path="map" element={<CrowdMap />} />
                <Route path="audience" element={<Audience />} />
                <Route path="bracelets" element={<Bracelets />} />
                <Route path="bracelets/:id" element={<Person />} />
                <Route path="groups" element={<Groups />} />
                <Route
                  path="payments"
                  element={<Placeholder icon={CreditCard} title="Payments" description="Merchants, what they sell, and charges as they happen." />}
                />
              </Route>
            </Routes>
          </BrowserRouter>
        </LiveEventsProvider>
      );
  }
}
