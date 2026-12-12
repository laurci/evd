import { useEffect, useState } from "react";
import { CreditCard, Map, Users } from "lucide-react";
import { BrowserRouter, Route, Routes } from "react-router";
import { Layout } from "@/components/layout";
import { fetchMe, login, type Me } from "@/lib/api";
import { LiveEventsProvider } from "@/lib/events";
import { Audience } from "@/pages/audience";
import { Bracelets } from "@/pages/bracelets";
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
      return <div className="grid min-h-svh place-items-center text-sm text-muted-foreground">Signing in…</div>;
    case "error":
      return <div className="grid min-h-svh place-items-center text-sm text-destructive">{auth.message}</div>;
    case "ready":
      return (
        <LiveEventsProvider>
          <BrowserRouter>
            <Routes>
              <Route element={<Layout me={auth.me} />}>
                <Route index element={<Overview />} />
                <Route
                  path="map"
                  element={<Placeholder icon={Map} title="Map" description="Where people are, and how they move between places." />}
                />
                <Route path="audience" element={<Audience />} />
                <Route path="bracelets" element={<Bracelets />} />
                <Route
                  path="groups"
                  element={<Placeholder icon={Users} title="Groups" description="Crews and who is in them." />}
                />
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
