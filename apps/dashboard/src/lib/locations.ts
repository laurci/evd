import { BraceletSchema, create, type Bracelet } from "@evd/sdk";
import type { Crowd } from "@/lib/api";
import { isPaired } from "@/lib/bracelets";
import { useLiveEvents } from "@/lib/events";
import { useReloadable, type Loadable } from "@/lib/use-api";

export interface LocatedBracelet {
  bracelet: Bracelet;
  /** The nearest place, or undefined if no basestation has heard it lately. */
  placeId: number | undefined;
}

const loadPaired = ({ api, festivalId }: Crowd) => api.bracelets.list({ festivalId }).then((r) => r.bracelets.filter(isPaired));

/** Every paired bracelet, then the unpaired ones heard lately. Who wears them loads once, where they are comes in live. */
export const useLocatedBracelets = (): Loadable<LocatedBracelet[]> => useReloadableBracelets().state;

/** The same, with a `reload` for after a change to who wears them. */
export function useReloadableBracelets() {
  const { state: paired, reload } = useReloadable(loadPaired, "until-loaded");
  const { positions } = useLiveEvents();
  return { state: locate(paired, positions), reload };
}

function locate(paired: Loadable<Bracelet[]>, positions: Loadable<ReadonlyMap<string, number>>): Loadable<LocatedBracelet[]> {
  if (paired.status !== "ready") return paired;
  if (positions.status !== "ready") return positions;
  const known = new Set(paired.data.map(({ id }) => id));
  const unpaired = [...positions.data.keys()]
    .filter((id) => !known.has(id))
    .sort()
    .map((id) => create(BraceletSchema, { id }));
  return {
    status: "ready",
    data: [...paired.data, ...unpaired].map((bracelet) => ({ bracelet, placeId: positions.data.get(bracelet.id) })),
  };
}
