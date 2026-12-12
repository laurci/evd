import type { Bracelet } from "@evd/sdk";
import { api } from "@/lib/api";
import { useLiveEvents } from "@/lib/events";
import { useApi, type Loadable } from "@/lib/use-api";

export interface LocatedBracelet {
  bracelet: Bracelet;
  /** The nearest place, or undefined if no basestation has heard it lately. */
  placeId: number | undefined;
}

async function loadBracelets() {
  const asOf = Date.now();
  const { bracelets } = await api.bracelets.list({});
  return { asOf, bracelets };
}

/** Every paired bracelet and where it is now: the last load, plus the moves seen since. */
export function useLocatedBracelets(): Loadable<LocatedBracelet[]> {
  const loaded = useApi(loadBracelets);
  const { moves } = useLiveEvents();
  if (loaded.status !== "ready") return loaded;
  const { asOf, bracelets } = loaded.data;
  return {
    status: "ready",
    data: bracelets.map((bracelet) => {
      const move = moves.get(bracelet.id);
      const placeId = move && move.receivedAt >= asOf ? move.placeId : bracelet.location?.placeId;
      return { bracelet, placeId };
    }),
  };
}
