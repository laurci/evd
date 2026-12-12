import { createContext, useContext, useEffect, useState, type ReactNode } from "react";
import { connectEvents, type ConnectionState } from "@evd/sdk/web";
import type { Loadable } from "@/lib/use-api";

/** The nearest place of every bracelet heard in the last two minutes. */
type Positions = ReadonlyMap<string, number>;

interface LiveEvents {
  state: ConnectionState;
  /** When each event of the last minute came in. */
  arrivals: number[];
  /** Latest status per place, for the places we have heard about since connecting. */
  placeOnline: ReadonlyMap<number, boolean>;
  /** Kept while reconnecting, then replaced by what the API sends first. */
  positions: Loadable<Positions>;
}

const LiveEventsContext = createContext<LiveEvents>({
  state: "connecting",
  arrivals: [],
  placeOnline: new Map(),
  positions: { status: "loading" },
});

export function LiveEventsProvider({ children }: { children: ReactNode }) {
  const [state, setState] = useState<ConnectionState>("connecting");
  const [arrivals, setArrivals] = useState<number[]>([]);
  const [placeOnline, setPlaceOnline] = useState<ReadonlyMap<number, boolean>>(new Map());
  const [positions, setPositions] = useState<Loadable<Positions>>({ status: "loading" });

  useEffect(() => {
    const updatePositions = (change: (positions: Map<string, number>) => void) =>
      setPositions((prev) => {
        if (prev.status !== "ready") return prev;
        const data = new Map(prev.data);
        change(data);
        return { status: "ready", data };
      });

    const conn = connectEvents(window.location.origin, {}, (event) => {
      if (event.kind.case === "positions") {
        setPositions({ status: "ready", data: new Map(Object.entries(event.kind.value.places)) });
        return;
      }
      const now = Date.now();
      setArrivals((prev) => [...prev.filter((t) => now - t < 60_000), now]);
      if (event.kind.case === "placeStatus") {
        const { placeId, online } = event.kind.value;
        setPlaceOnline((prev) => new Map(prev).set(placeId, online));
      }
      if (event.kind.case === "moved") {
        const { bracelet, toPlace } = event.kind.value;
        updatePositions((all) => all.set(bracelet, toPlace));
      }
      if (event.kind.case === "lost") {
        const { bracelets } = event.kind.value;
        updatePositions((all) => bracelets.forEach((bracelet) => all.delete(bracelet)));
      }
    }, (next) => {
      setState(next);
      if (next === "connecting") setPlaceOnline(new Map());
      if (next === "closed") setPositions((prev) => (prev.status === "ready" ? prev : { status: "error" }));
    });
    return () => conn.close();
  }, []);

  return (
    <LiveEventsContext.Provider value={{ state, arrivals, placeOnline, positions }}>
      {children}
    </LiveEventsContext.Provider>
  );
}

export function useLiveEvents() {
  return useContext(LiveEventsContext);
}
