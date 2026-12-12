import { createContext, useContext, useEffect, useRef, useState, type ReactNode } from "react";
import type { Event } from "@evd/sdk";
import { connectEvents, type ConnectionState } from "@evd/sdk/web";

const FEED_LIMIT = 200;

interface LiveEvents {
  state: ConnectionState;
  feed: Event[];
  arrivals: number[];
}

const LiveEventsContext = createContext<LiveEvents>({ state: "connecting", feed: [], arrivals: [] });

export function LiveEventsProvider({ children }: { children: ReactNode }) {
  const [state, setState] = useState<ConnectionState>("connecting");
  const [feed, setFeed] = useState<Event[]>([]);
  const arrivals = useRef<number[]>([]);

  useEffect(() => {
    const conn = connectEvents(window.location.origin, {}, (event) => {
      const now = Date.now();
      arrivals.current = [...arrivals.current.filter((t) => now - t < 60_000), now];
      setFeed((prev) => [event, ...prev].slice(0, FEED_LIMIT));
    }, setState);
    return () => conn.close();
  }, []);

  return (
    <LiveEventsContext.Provider value={{ state, feed, arrivals: arrivals.current }}>
      {children}
    </LiveEventsContext.Provider>
  );
}

export function useLiveEvents() {
  return useContext(LiveEventsContext);
}
