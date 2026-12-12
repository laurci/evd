import { useCallback, useEffect, useRef, useState } from "react";

export type Loadable<T> = { status: "loading" } | { status: "ready"; data: T } | { status: "error" };

const REFRESH_MS = 30_000;

/**
 * Loads now, whenever `reload` is called, and every 30 s: for good, or only until it has loaded once.
 * `load` must be stable. A failed refresh keeps the last data.
 */
export function useReloadable<T>(load: () => Promise<T>, refresh: "forever" | "until-loaded" = "forever") {
  const [state, setState] = useState<Loadable<T>>({ status: "loading" });
  const newest = useRef(0);
  const loaded = useRef(false);

  const reload = useCallback(async () => {
    const request = ++newest.current;
    const next = await load().then(
      (data): Loadable<T> => ({ status: "ready", data }),
      (): Loadable<T> => ({ status: "error" }),
    );
    if (request !== newest.current) return;
    if (next.status === "ready") loaded.current = true;
    setState((prev) => (next.status === "error" && prev.status === "ready" ? prev : next));
  }, [load]);

  useEffect(() => {
    void reload();
    const id = setInterval(() => {
      if (refresh === "forever" || !loaded.current) void reload();
    }, REFRESH_MS);
    return () => {
      newest.current++;
      clearInterval(id);
    };
  }, [reload, refresh]);

  return { state, reload };
}

export function useApi<T>(load: () => Promise<T>): Loadable<T> {
  return useReloadable(load).state;
}
