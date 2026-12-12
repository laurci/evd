import type { Path, Place } from "@evd/sdk";
import type { Crowd } from "@/lib/api";

/** Everyone who went straight from one place on the map to another. */
export interface Route {
  from: Place;
  to: Place;
  trips: number;
}

/** The places someone went to, one after the other. */
export type Trail = Pick<Path, "bracelet" | "placeIds">;

export const loadPaths = ({ api, festivalId }: Crowd): Promise<Trail[]> => api.bracelets.paths({ festivalId }).then((r) => r.paths);

/** Adds up the trails, busiest route first. Stops at places that aren't on the map are left out. */
export function toRoutes(trails: Trail[], places: Place[]): Route[] {
  const byId = new Map(places.map((place) => [place.id, place]));
  const routes = new Map<string, Route>();
  for (const { placeIds } of trails) {
    let from: Place | undefined;
    for (const id of placeIds) {
      const to = byId.get(id);
      if (!to || to === from) continue;
      if (from) {
        const key = `${from.id}-${to.id}`;
        const route = routes.get(key);
        if (route) route.trips++;
        else routes.set(key, { from, to, trips: 1 });
      }
      from = to;
    }
  }
  return [...routes.values()].sort((a, b) => b.trips - a.trips || a.from.id - b.from.id || a.to.id - b.to.id);
}
