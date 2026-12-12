import { useEffect, useState } from "react";
import { BrowserRouter, Navigate, Route, Routes } from "react-router";
import type { Festival } from "@evd/sdk";
import { Layout, LayoutSkeleton } from "@/components/layout";
import { api, fetchMe, login, type Me } from "@/lib/api";
import { LiveEventsProvider } from "@/lib/events";
import { FestivalsProvider, lastOpened } from "@/lib/festivals";
import { Audience } from "@/pages/audience";
import { Bracelets } from "@/pages/bracelets";
import { Groups } from "@/pages/groups";
import { Overview } from "@/pages/overview";
import { Person } from "@/pages/person";
import { Payments } from "@/pages/payments";
import { Settings } from "@/pages/settings";

type Session =
  | { status: "loading" }
  | { status: "ready"; me: Me; demo: boolean; festivals: Festival[]; first: Festival }
  | { status: "error"; message: string };

async function start(): Promise<Session> {
  const me = await fetchMe();
  if (!me) {
    login();
    return { status: "loading" };
  }
  const [{ demo }, { festivals }] = await Promise.all([api.installation.settings({}), api.festivals.list({})]);
  const first = lastOpened(festivals);
  if (!first) return { status: "error", message: "This installation has no events." };
  return { status: "ready", me, demo, festivals, first };
}

export function App() {
  const [session, setSession] = useState<Session>({ status: "loading" });

  useEffect(() => {
    start().then(setSession, (e: unknown) => setSession({ status: "error", message: String(e) }));
  }, []);

  switch (session.status) {
    case "loading":
      return <LayoutSkeleton />;
    case "error":
      return <div className="grid min-h-svh place-items-center text-sm text-destructive">{session.message}</div>;
    case "ready":
      return (
        <FestivalsProvider festivals={session.festivals} first={session.first}>
          <LiveEventsProvider>
            <BrowserRouter>
              <Routes>
                <Route element={<Layout me={session.me} demo={session.demo} />}>
                  <Route index element={<Overview />} />
                  <Route path="audience" element={<Audience />} />
                  <Route path="bracelets" element={<Bracelets />} />
                  <Route path="bracelets/:id" element={<Person />} />
                  <Route path="groups" element={<Groups />} />
                  <Route path="payments" element={<Payments />} />
                  <Route path="settings" element={<Settings />} />
                  <Route path="*" element={<Navigate to="/" replace />} />
                </Route>
              </Routes>
            </BrowserRouter>
          </LiveEventsProvider>
        </FestivalsProvider>
      );
  }
}
