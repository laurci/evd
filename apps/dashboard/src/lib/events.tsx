import { createContext, useContext, useEffect, useState, type ReactNode } from "react";
import { connectEvents, type ConnectionState } from "@evd/sdk/web";

export interface Move {
  placeId: number;
  receivedAt: number;
}

interface LiveEvents {
  state: ConnectionState;
  /** When each event of the last minute came in. */
  arrivals: number[];
  /** Latest status per place, for the places we have heard about since connecting. */
  placeOnline: ReadonlyMap<number, boolean>;
  /** Latest move per bracelet since connecting. */
  moves: ReadonlyMap<string, Move>;
}

const LiveEventsContext = createContext<LiveEvents>({
  state: "connecting",
  arrivals: [],
  placeOnline: new Map(),
  moves: new Map(),
});

export function LiveEventsProvider({ children }: { children: ReactNode }) {
  const [state, setState] = useState<ConnectionState>("connecting");
  const [arrivals, setArrivals] = useState<number[]>([]);
  const [placeOnline, setPlaceOnline] = useState<ReadonlyMap<number, boolean>>(new Map());
  const [moves, setMoves] = useState<ReadonlyMap<string, Move>>(new Map());

  useEffect(() => {
    const conn = connectEvents(window.location.origin, {}, (event) => {
      const now = Date.now();
      setArrivals((prev) => [...prev.filter((t) => now - t < 60_000), now]);
      if (event.kind.case === "placeStatus") {
        const { placeId, online } = event.kind.value;
        setPlaceOnline((prev) => new Map(prev).set(placeId, online));
      }
      if (event.kind.case === "moved") {
        const { bracelet, toPlace } = event.kind.value;
        setMoves((prev) => new Map(prev).set(bracelet, { placeId: toPlace, receivedAt: now }));
      }
    }, (next) => {
      setState(next);
      if (next === "connecting") {
        setPlaceOnline(new Map());
        setMoves(new Map());
      }
    });
    return () => conn.close();
  }, []);

  return (
    <LiveEventsContext.Provider value={{ state, arrivals, placeOnline, moves }}>
      {children}
    </LiveEventsContext.Provider>
  );
}

export function useLiveEvents() {
  return useContext(LiveEventsContext);
}
