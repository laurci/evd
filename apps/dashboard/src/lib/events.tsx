import { createContext, useCallback, useContext, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { timestampDate, type Charge, type Moved, type Subject } from "@evd/sdk";
import { connectEvents, type ConnectionState } from "@evd/sdk/web";
import { useFestivals } from "@/lib/festivals";
import type { Loadable } from "@/lib/use-api";

/** The nearest place of every bracelet heard in the last two minutes. */
type Positions = ReadonlyMap<string, number>;

/** Returns what stops it. */
type Listen<T> = (listener: (value: T) => void) => () => void;

interface LiveEvents {
  state: ConnectionState;
  /** When the last event came in, other than readings. */
  changedAt: number | undefined;
  /** Latest status per place, for the places we have heard about since connecting. */
  placeOnline: ReadonlyMap<number, boolean>;
  /** Kept while reconnecting, then replaced by what the API sends first. */
  positions: Loadable<Positions>;
  /** Calls back for everyone who goes from one place to another. */
  onMove: Listen<Moved>;
  /** Calls back for every payment once it is approved or declined. */
  onCharge: Listen<Charge>;
  /** Calls back with everything that has to be loaded again. */
  onChange: Listen<Subject[]>;
}

const LiveEventsContext = createContext<LiveEvents>({
  state: "connecting",
  changedAt: undefined,
  placeOnline: new Map(),
  positions: { status: "loading" },
  onMove: () => () => undefined,
  onCharge: () => () => undefined,
  onChange: () => () => undefined,
});

/** How often basestations heard a bracelet. */
export interface Readings {
  /** The last one in `perSecond`, in seconds since 1970. */
  second: number;
  /** In each of the last 60 seconds, the oldest first. */
  perSecond: number[];
}

/** On its own, because it changes every second. */
const ReadingsContext = createContext<Readings | undefined>(undefined);

function useListeners<T>(): [listen: Listen<T>, tell: (value: T) => void] {
  const listeners = useRef(new Set<(value: T) => void>());
  const listen = useCallback((listener: (value: T) => void) => {
    listeners.current.add(listener);
    return () => void listeners.current.delete(listener);
  }, []);
  const tell = useCallback((value: T) => listeners.current.forEach((listener) => listener(value)), []);
  return [listen, tell];
}

export function LiveEventsProvider({ children }: { children: ReactNode }) {
  const { url, festivalId } = useFestivals().crowd;
  const [state, setState] = useState<ConnectionState>("connecting");
  const [changedAt, setChangedAt] = useState<number>();
  const [readings, setReadings] = useState<Readings>();
  const [placeOnline, setPlaceOnline] = useState<ReadonlyMap<number, boolean>>(new Map());
  const [positions, setPositions] = useState<Loadable<Positions>>({ status: "loading" });
  const [onMove, tellMove] = useListeners<Moved>();
  const [onCharge, tellCharge] = useListeners<Charge>();
  const [onChange, tellChange] = useListeners<Subject[]>();

  useEffect(() => {
    const updatePositions = (change: (positions: Map<string, number>) => void) =>
      setPositions((prev) => {
        if (prev.status !== "ready") return prev;
        const data = new Map(prev.data);
        change(data);
        return { status: "ready", data };
      });

    setPositions({ status: "loading" });
    const conn = connectEvents(url, { festivalId }, (event) => {
      if (event.kind.case === "positions") {
        setPositions({ status: "ready", data: new Map(Object.entries(event.kind.value.places)) });
        return;
      }
      if (event.kind.case === "readings") {
        const at = event.at ? timestampDate(event.at).getTime() : Date.now();
        setReadings({ second: Math.floor(at / 1000), perSecond: event.kind.value.perSecond });
        return;
      }
      setChangedAt(Date.now());
      if (event.kind.case === "placeStatus") {
        const { placeId, online } = event.kind.value;
        setPlaceOnline((prev) => new Map(prev).set(placeId, online));
      }
      if (event.kind.case === "moved") {
        const { bracelet, toPlace } = event.kind.value;
        updatePositions((all) => all.set(bracelet, toPlace));
        tellMove(event.kind.value);
      }
      if (event.kind.case === "charge") tellCharge(event.kind.value);
      if (event.kind.case === "changed") tellChange(event.kind.value.subjects);
      if (event.kind.case === "lost") {
        const { bracelets } = event.kind.value;
        updatePositions((all) => bracelets.forEach((bracelet) => all.delete(bracelet)));
      }
    }, (next) => {
      setState(next);
      if (next !== "open") setReadings(undefined);
      if (next === "connecting") setPlaceOnline(new Map());
      if (next === "closed") setPositions((prev) => (prev.status === "ready" ? prev : { status: "error" }));
    });
    return () => conn.close();
  }, [url, festivalId, tellMove, tellCharge, tellChange]);

  const live = useMemo(
    () => ({ state, changedAt, placeOnline, positions, onMove, onCharge, onChange }),
    [state, changedAt, placeOnline, positions, onMove, onCharge, onChange],
  );
  return (
    <LiveEventsContext.Provider value={live}>
      <ReadingsContext.Provider value={readings}>{children}</ReadingsContext.Provider>
    </LiveEventsContext.Provider>
  );
}

export function useLiveEvents() {
  return useContext(LiveEventsContext);
}

/** Undefined while there is no connection. */
export function useReadings() {
  return useContext(ReadingsContext);
}
