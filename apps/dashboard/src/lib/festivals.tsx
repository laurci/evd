import { createContext, useCallback, useContext, useEffect, useMemo, useState, type ReactNode } from "react";
import type { Festival } from "@evd/sdk";
import { api } from "@/lib/api";
import { visible } from "@/lib/branding";
import { riseOver } from "@/lib/motion";

const CURRENT_KEY = "evd.event";

/** What organizers choose about an event. */
export type Look = Pick<Festival, "name" | "primaryColor" | "highlightColor" | "logo">;

/** What the dashboard calls events. In code they're festivals, because an `Event` is a live update from the API. */
interface Festivals {
  all: Festival[];
  /** The one the map, places and basestations on screen belong to. */
  current: Festival;
  switchTo: (festival: Festival) => void;
  /** Also switches to it. */
  create: (look: Look) => Promise<void>;
  /** Changes the current one. */
  update: (look: Look) => Promise<void>;
  /** Deletes the current one and switches to another. */
  remove: () => Promise<void>;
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
    riseOver(visible(festival.highlightColor), () => setCurrent(festival));
  }, []);

  const create = useCallback(
    async (look: Look) => {
      const festival = await api.festivals.create(look);
      setAll((prev) => [...prev, festival]);
      switchTo(festival);
    },
    [switchTo],
  );

  const { id } = current;
  const update = useCallback(
    async (look: Look) => {
      const festival = await api.festivals.update({ id, ...look });
      setAll((prev) => prev.map((other) => (other.id === id ? festival : other)));
      switchTo(festival);
    },
    [id, switchTo],
  );

  const remove = useCallback(async () => {
    const others = all.filter((other) => other.id !== id);
    const [next] = others;
    if (!next) return;
    await api.festivals.delete({ id });
    setAll(others);
    switchTo(next);
  }, [all, id, switchTo]);

  const value = useMemo(() => ({ all, current, switchTo, create, update, remove }), [all, current, switchTo, create, update, remove]);
  return <FestivalsContext.Provider value={value}>{children}</FestivalsContext.Provider>;
}

export function useFestivals(): Festivals {
  const festivals = useContext(FestivalsContext);
  if (!festivals) throw new Error("useFestivals needs a FestivalsProvider");
  return festivals;
}
