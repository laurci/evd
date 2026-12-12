import { useEffect, useState } from "react";
import { BrowserRouter, Route, Routes } from "react-router";
import { Layout } from "@/components/layout";
import { fetchMe, login, type Me } from "@/lib/api";
import { LiveEventsProvider } from "@/lib/events";
import { Overview } from "@/pages/overview";
import { Placeholder } from "@/pages/placeholder";

type Auth = { status: "loading" } | { status: "ready"; me: Me } | { status: "error"; message: string };

export function App() {
  const [auth, setAuth] = useState<Auth>({ status: "loading" });

  useEffect(() => {
    fetchMe().then(
      (me) => (me ? setAuth({ status: "ready", me }) : login()),
      (e: unknown) => setAuth({ status: "error", message: String(e) }),
    );
  }, []);

  switch (auth.status) {
    case "loading":
      return <div className="grid min-h-svh place-items-center font-mono text-sm text-muted-foreground">signing in…</div>;
    case "error":
      return <div className="grid min-h-svh place-items-center font-mono text-sm text-destructive">{auth.message}</div>;
    case "ready":
      return (
        <LiveEventsProvider>
          <BrowserRouter>
            <Routes>
              <Route element={<Layout me={auth.me} />}>
                <Route index element={<Overview />} />
                <Route path="map" element={<Placeholder title="Map" description="Occupancy heatmap and crowd flows." />} />
                <Route path="bracelets" element={<Placeholder title="Bracelets" description="Paired bracelets and their last known place." />} />
                <Route path="groups" element={<Placeholder title="Groups" description="Friend groups and their members." />} />
                <Route path="payments" element={<Placeholder title="Payments" description="Merchants, inventory and the charge stream." />} />
              </Route>
            </Routes>
          </BrowserRouter>
        </LiveEventsProvider>
      );
  }
}
