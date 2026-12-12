import type { Activity, Audience, Dimension, Insights } from "@/lib/insights";
import type { View } from "@/lib/insights-view";

/** What every tab of the Insights page shows: who was picked, and whom they're compared with. */
export interface Slice {
  insights: Insights;
  /** Everyone in the chosen time. */
  everyone: Activity[];
  people: Activity[];
  /** How they were picked. */
  audience: Audience;
  /** Undefined when they are everyone, so there's nobody to compare them with. */
  others: Activity[] | undefined;
  /** "Women aged 20–24". */
  who: string;
  /** "everyone else". */
  versus: string;
  placeName: (id: number) => string;
  toggle: (dimension: Dimension, value: string) => void;
  change: (changes: Partial<View>) => void;
}
