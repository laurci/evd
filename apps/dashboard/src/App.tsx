import { useEffect, useState } from "react";
import { BrowserRouter, Navigate, Route, Routes } from "react-router";
import type { Festival } from "@evd/sdk";
import { Layout, LayoutSkeleton } from "@/components/layout";
import { api, fetchMe, onSignedOut, type Me } from "@/lib/api";
import { LiveEventsProvider } from "@/lib/events";
import { FestivalsProvider, lastOpened } from "@/lib/festivals";
import { Audience } from "@/pages/audience";
import { Group } from "@/pages/group";
import { Groups } from "@/pages/groups";
import { History } from "@/pages/history";
import { Insights } from "@/pages/insights";
import { Media } from "@/pages/media";
import { Merchant } from "@/pages/merchant";
import { Overview } from "@/pages/overview";
import { Person } from "@/pages/person";
import { Place } from "@/pages/place";
import { Payments } from "@/pages/payments";
import { Schedule } from "@/pages/schedule";
import { Settings } from "@/pages/settings";
import { SignIn } from "@/pages/sign-in";
import { Users } from "@/pages/users";

type Session =
  | { status: "loading" }
  | { status: "signed-out" }
  | { status: "ready"; me: Me; demo: boolean; demoFestivals: number[]; festivals: Festival[]; first: Festival }
  | { status: "error"; message: string };

async function start(): Promise<Session> {
  const me = await fetchMe();
  if (!me) return { status: "signed-out" };
  const [{ demo, demoFestivals }, { festivals }] = await Promise.all([api.installation.settings({}), api.festivals.list({})]);
  const first = lastOpened(festivals);
  if (!first) return { status: "error", message: "This installation has no events." };
  return { status: "ready", me, demo, demoFestivals, festivals, first };
}

export function App() {
  const [session, setSession] = useState<Session>({ status: "loading" });

  useEffect(() => {
    onSignedOut(() => setSession({ status: "signed-out" }));
    start().then(setSession, (e: unknown) =>
      setSession((session) => (session.status === "signed-out" ? session : { status: "error", message: String(e) })),
    );
  }, []);

  switch (session.status) {
    case "loading":
      return <LayoutSkeleton />;
    case "signed-out":
      return <SignIn />;
    case "error":
      return <div className="grid min-h-svh place-items-center text-sm text-destructive">{session.message}</div>;
    case "ready":
      return (
        <FestivalsProvider festivals={session.festivals} first={session.first} demoFestivals={session.demoFestivals}>
          <LiveEventsProvider>
            <BrowserRouter>
              <Routes>
                <Route element={<Layout me={session.me} demo={session.demo} />}>
                  <Route index element={<Overview />} />
                  <Route path="history" element={<History />} />
                  <Route path="audience" element={<Audience />} />
                  <Route path="insights" element={<Insights />} />
                  <Route path="insights/places/:id" element={<Place />} />
                  <Route path="users" element={<Users />} />
                  <Route path="users/:id" element={<Person />} />
                  <Route path="groups" element={<Groups />} />
                  <Route path="groups/:id" element={<Group />} />
                  <Route path="schedule" element={<Schedule />} />
                  <Route path="media" element={<Media />} />
                  <Route path="payments" element={<Payments />} />
                  <Route path="payments/:id" element={<Merchant />} />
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
