import { PlaceKind, type Place } from "@evd/sdk";
import { api } from "@/lib/api";

/** A basestation. One that isn't on the map yet has no place, just its number. */
export type Station = Pick<Place, "id" | "name" | "online">;

export const PLACE_KINDS: [PlaceKind, string][] = [
  [PlaceKind.STAGE, "Stage"],
  [PlaceKind.BAR, "Bar"],
  [PlaceKind.FOOD, "Food"],
  [PlaceKind.SHOP, "Shop"],
  [PlaceKind.ENTRANCE, "Entrance"],
  [PlaceKind.CAMPING, "Camping"],
  [PlaceKind.TOILETS, "Toilets"],
  [PlaceKind.UNSPECIFIED, "Other"],
];

export function kindLabel(kind: PlaceKind): string {
  return PLACE_KINDS.find(([value]) => value === kind)?.[1] ?? "Other";
}

/** The places of every event. A bracelet can be at any of them. */
export const loadPlaces = (): Promise<Place[]> => api.places.list({}).then((r) => r.places);

/** Looks up a place's name. A basestation that isn't on the map has none. */
export function placeNamer(places: Place[]): (id: number) => string {
  const names = new Map(places.map((p) => [p.id, p.name]));
  return (id) => names.get(id) ?? `Place ${id}`;
}
