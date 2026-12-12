import { Subject, type Person } from "@evd/sdk";
import type { Crowd } from "@/lib/api";
import { useLiveEvents } from "@/lib/events";
import { mapLoaded, useReloadable, type Loadable } from "@/lib/use-api";

export interface LocatedPerson {
  person: Person;
  name: string;
  /** The place nearest to a bracelet of theirs, or undefined if no basestation has heard one lately. */
  placeId: number | undefined;
}

/** Heard lately, but nobody wears it. */
export interface UnpairedBracelet {
  id: string;
  placeId: number;
}

interface Everyone {
  people: LocatedPerson[];
  unpaired: UnpairedBracelet[];
}

export const nameOf = (person: Person) => person.profile?.displayName ?? "";

export const loadPeople = ({ api, festivalId }: Crowd) => api.attendees.list({ festivalId }).then((r) => r.people);

/** Everyone who has signed up, with or without a bracelet. Where they are comes in live. `reload` is for after a change to who wears what. */
export function useEveryone(): { state: Loadable<Everyone>; reload: () => Promise<void> } {
  const { state: people, reload } = useReloadable(loadPeople, { subject: Subject.BRACELETS });
  const { positions } = useLiveEvents();
  if (people.status === "ready" && positions.status !== "ready") return { state: positions, reload };
  const places: ReadonlyMap<string, number> = positions.status === "ready" ? positions.data : new Map();
  return { state: mapLoaded(people, (people) => locate(people, places)), reload };
}

function locate(people: Person[], places: ReadonlyMap<string, number>): Everyone {
  const worn = new Set(people.flatMap(({ bracelets }) => bracelets.map(({ id }) => id)));
  return {
    people: people.map((person) => ({
      person,
      name: nameOf(person),
      placeId: person.bracelets.map(({ id }) => places.get(id)).find((place) => place !== undefined),
    })),
    unpaired: [...places]
      .filter(([id]) => !worn.has(id))
      .map(([id, placeId]) => ({ id, placeId }))
      .sort((a, b) => a.id.localeCompare(b.id)),
  };
}
