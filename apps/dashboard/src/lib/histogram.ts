import type { Bar } from "@/components/charts";

const STEPS = [1, 2, 2.5, 5];

/** A round number at or above this one. */
function roundUp(value: number): number {
  const power = 10 ** Math.floor(Math.log10(value));
  return ([...STEPS, 10].find((step) => step * power >= value) ?? 10) * power;
}

const BUCKETS = 10;

/**
 * Which part of the people is in each bucket. Nothing has a bucket of its own, and the last one has no end, so that
 * a few who are far off don't squeeze everyone else together. Values are in a unit that reads well, such as hours.
 */
export function histogram(values: number[], others: number[] | undefined, nothing: string): Bar[] {
  const sorted = [...values, ...(others ?? [])].filter((value) => value > 0).sort((a, b) => a - b);
  const step = roundUp((sorted[Math.floor(sorted.length * 0.95)] ?? 1) / BUCKETS);
  const bucketOf = (value: number) => (value <= 0 ? 0 : Math.min(BUCKETS, Math.ceil(value / step)));
  const share = (all: number[], bucket: number) => all.filter((value) => bucketOf(value) === bucket).length / Math.max(1, all.length);
  const text = (value: number) => value.toLocaleString("en", { maximumFractionDigits: 1 });
  return Array.from({ length: BUCKETS + 1 }, (_, bucket) => ({
    label: bucket === 0 ? nothing : bucket === BUCKETS ? `${text((bucket - 1) * step)}+` : `${text((bucket - 1) * step)}–${text(bucket * step)}`,
    value: share(values, bucket),
    other: others && share(others, bucket),
  }));
}
