import { createContext, useCallback, useContext, useEffect, useMemo, useState, type ReactNode } from "react";
import type { Festival } from "@evd/sdk";
import { api } from "@/lib/api";

const CURRENT_KEY = "evd.event";

export type NewFestival = Pick<Festival, "name" | "primaryColor" | "highlightColor" | "logo">;

/** What the dashboard calls events. In code they're festivals, because an `Event` is a live update from the API. */
interface Festivals {
  all: Festival[];
  /** The one the map, places and basestations on screen belong to. */
  current: Festival;
  switchTo: (festival: Festival) => void;
  /** Also switches to it. */
  create: (festival: NewFestival) => Promise<void>;
}

const FestivalsContext = createContext<Festivals | null>(null);

export function lastOpened(festivals: Festival[]): Festival | undefined {
  const id = Number(localStorage.getItem(CURRENT_KEY));
  return festivals.find((festival) => festival.id === id) ?? festivals[0];
}

export function FestivalsProvider({ festivals, first, children }: { festivals: Festival[]; first: Festival; children: ReactNode }) {
  const [all, setAll] = useState(festivals);
  const [current, setCurrent] = useState(first);

  useEffect(() => {
    document.title = `${current.name} · evd`;
  }, [current]);

  const switchTo = useCallback((festival: Festival) => {
    localStorage.setItem(CURRENT_KEY, String(festival.id));
    setCurrent(festival);
  }, []);

  const create = useCallback(
    async (draft: NewFestival) => {
      const festival = await api.festivals.create(draft);
      setAll((prev) => [...prev, festival]);
      switchTo(festival);
    },
    [switchTo],
  );

  const value = useMemo(() => ({ all, current, switchTo, create }), [all, current, switchTo, create]);
  return <FestivalsContext.Provider value={value}>{children}</FestivalsContext.Provider>;
}

export function useFestivals(): Festivals {
  const festivals = useContext(FestivalsContext);
  if (!festivals) throw new Error("useFestivals needs a FestivalsProvider");
  return festivals;
}
