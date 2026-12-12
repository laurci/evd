import { createContext, useContext, useEffect, useRef, useState, type ReactNode } from "react";
import type { Event } from "@evd/sdk";
import { connectEvents, type ConnectionState } from "@evd/sdk/web";

const FEED_LIMIT = 200;

export interface Move {
  placeId: number;
  receivedAt: number;
}

/** `seq` counts up, and tells entries apart once old ones drop off. */
export interface FeedEntry {
  seq: number;
  event: Event;
}

interface LiveEvents {
  state: ConnectionState;
  /** Newest first. */
  feed: FeedEntry[];
  arrivals: number[];
  /** Latest status per place, for the places we have heard about since connecting. */
  placeOnline: ReadonlyMap<number, boolean>;
  /** Latest move per bracelet since connecting. */
  moves: ReadonlyMap<string, Move>;
}

const LiveEventsContext = createContext<LiveEvents>({
  state: "connecting",
  feed: [],
  arrivals: [],
  placeOnline: new Map(),
  moves: new Map(),
});

export function LiveEventsProvider({ children }: { children: ReactNode }) {
  const [state, setState] = useState<ConnectionState>("connecting");
  const [feed, setFeed] = useState<FeedEntry[]>([]);
  const [placeOnline, setPlaceOnline] = useState<ReadonlyMap<number, boolean>>(new Map());
  const [moves, setMoves] = useState<ReadonlyMap<string, Move>>(new Map());
  const arrivals = useRef<number[]>([]);

  useEffect(() => {
    const conn = connectEvents(window.location.origin, {}, (event) => {
      const now = Date.now();
      arrivals.current = [...arrivals.current.filter((t) => now - t < 60_000), now];
      setFeed((prev) => [{ seq: (prev[0]?.seq ?? 0) + 1, event }, ...prev].slice(0, FEED_LIMIT));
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
    <LiveEventsContext.Provider value={{ state, feed, arrivals: arrivals.current, placeOnline, moves }}>
      {children}
    </LiveEventsContext.Provider>
  );
}

export function useLiveEvents() {
  return useContext(LiveEventsContext);
}
