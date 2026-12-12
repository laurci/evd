import { useEffect, useState } from "react";

export type Loadable<T> = { status: "loading" } | { status: "ready"; data: T } | { status: "error" };

const REFRESH_MS = 30_000;

/** Loads now and every 30 s. `load` must be stable. A failed refresh keeps the last data. */
export function useApi<T>(load: () => Promise<T>): Loadable<T> {
  const [state, setState] = useState<Loadable<T>>({ status: "loading" });

  useEffect(() => {
    let mounted = true;
    const refresh = () =>
      load().then(
        (data) => mounted && setState({ status: "ready", data }),
        () => mounted && setState((prev) => (prev.status === "ready" ? prev : { status: "error" })),
      );
    void refresh();
    const id = setInterval(refresh, REFRESH_MS);
    return () => {
      mounted = false;
      clearInterval(id);
    };
  }, [load]);

  return state;
}
