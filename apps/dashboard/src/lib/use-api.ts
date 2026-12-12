import { useCallback, useEffect, useRef, useState } from "react";
import type { EvdClient } from "@evd/sdk";
import { useFestivals } from "@/lib/festivals";

export type Loadable<T> = { status: "loading" } | { status: "ready"; data: T } | { status: "error" };

const REFRESH_MS = 30_000;

export function mapLoaded<T, U>(loadable: Loadable<T>, change: (data: T) => U): Loadable<U> {
  return loadable.status === "ready" ? { status: "ready", data: change(loadable.data) } : loadable;
}

/**
 * Loads now, whenever `reload` is called, and every 30 s: for good, or only until it has loaded once.
 * `load` must be stable, and another one starts over. It gets the API that answers for who is at the current event.
 * A failed refresh keeps the last data.
 */
export function useReloadable<T>(load: (crowd: EvdClient) => Promise<T>, refresh: "forever" | "until-loaded" = "forever") {
  const { api: crowd } = useFestivals().crowd;
  const [state, setState] = useState<{ of?: typeof load; loadable: Loadable<T> }>({ loadable: { status: "loading" } });
  const newest = useRef(0);
  const loaded = useRef(false);

  const reload = useCallback(async () => {
    const request = ++newest.current;
    const next = await load(crowd).then(
      (data): Loadable<T> => ({ status: "ready", data }),
      (): Loadable<T> => ({ status: "error" }),
    );
    if (request !== newest.current) return;
    if (next.status === "ready") loaded.current = true;
    setState((prev) => (next.status === "error" && prev.of === load && prev.loadable.status === "ready" ? prev : { of: load, loadable: next }));
  }, [load, crowd]);

  useEffect(() => {
    loaded.current = false;
    void reload();
    const id = setInterval(() => {
      if (refresh === "forever" || !loaded.current) void reload();
    }, REFRESH_MS);
    return () => {
      newest.current++;
      clearInterval(id);
    };
  }, [reload, refresh]);

  const current: Loadable<T> = state.of === load ? state.loadable : { status: "loading" };
  return { state: current, reload };
}

export function useApi<T>(load: (crowd: EvdClient) => Promise<T>): Loadable<T> {
  return useReloadable(load).state;
}
