import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import type { Subject } from "@evd/sdk";
import type { Crowd } from "@/lib/api";
import { useLiveEvents } from "@/lib/events";
import { useFestivals } from "@/lib/festivals";

export type Loadable<T> = { status: "loading" } | { status: "ready"; data: T } | { status: "error" };

const REFRESH_MS = 30_000;

export function mapLoaded<T, U>(loadable: Loadable<T>, change: (data: T) => U): Loadable<U> {
  return loadable.status === "ready" ? { status: "ready", data: change(loadable.data) } : loadable;
}

interface Refresh {
  /** What it loads, to load it again as soon as that changes. */
  subject?: Subject;
  /** Every 30 s for good, or only until it has loaded once. */
  every30s?: "forever" | "until-loaded";
}

/**
 * Loads now, whenever `reload` is called, every 30 s, and when the API says that the `subject` has changed.
 * `load` must be stable. Another one, or another event, starts over. It gets who is at the current event.
 * A failed refresh keeps the last data.
 */
export function useReloadable<T>(load: (crowd: Crowd) => Promise<T>, { subject, every30s = "forever" }: Refresh = {}) {
  const { crowd } = useFestivals();
  const { onChange } = useLiveEvents();
  const fetch = useMemo(() => () => load(crowd), [load, crowd]);
  const [state, setState] = useState<{ of?: typeof fetch; loadable: Loadable<T> }>({ loadable: { status: "loading" } });
  const newest = useRef(0);
  const shown = useRef(0);
  const loaded = useRef(false);

  const reload = useCallback(async () => {
    const request = ++newest.current;
    const next = await fetch().then(
      (data): Loadable<T> => ({ status: "ready", data }),
      (): Loadable<T> => ({ status: "error" }),
    );
    if (request < shown.current) return;
    shown.current = request;
    if (next.status === "ready") loaded.current = true;
    setState((prev) => (next.status === "error" && prev.of === fetch && prev.loadable.status === "ready" ? prev : { of: fetch, loadable: next }));
  }, [fetch]);

  useEffect(() => {
    loaded.current = false;
    void reload();
    const id = setInterval(() => {
      if (every30s === "forever" || !loaded.current) void reload();
    }, REFRESH_MS);
    return () => {
      shown.current = ++newest.current;
      clearInterval(id);
    };
  }, [reload, every30s]);

  useEffect(
    () => onChange((subjects) => void (subject !== undefined && subjects.includes(subject) && reload())),
    [onChange, subject, reload],
  );

  const current: Loadable<T> = state.of === fetch ? state.loadable : { status: "loading" };
  return { state: current, reload };
}

export function useApi<T>(load: (crowd: Crowd) => Promise<T>, subject?: Subject): Loadable<T> {
  return useReloadable(load, { subject }).state;
}
