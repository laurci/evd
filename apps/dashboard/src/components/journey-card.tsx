import { useState, type ReactNode } from "react";
import type { ChargeLine, Merchant } from "@evd/sdk";
import { ChartCard, Choice, Journey } from "@/components/insight-charts";
import { formatClock, formatDay } from "@/lib/format";
import { festivalDay, ranked, tally, type Purchase } from "@/lib/insights";

export interface JourneySpan {
  placeId: number;
  from: Date;
  to: Date;
  strength?: number;
  tip: ReactNode;
}

export interface JourneyMark {
  placeId: number;
  at: Date;
  tip: ReactNode;
}

/** "2 Draft beer, 1 Water", or undefined when the merchant charged a fixed amount. */
export const basketText = (lines: ChargeLine[]) => lines.map(({ quantity, name }) => `${quantity}\u00a0${name}`).join(", ") || undefined;

export const formatSpan = (from: Date, to: Date) => `${formatClock(from)}–${formatClock(to)}`;

/** Payments go where the merchant is. Merchants without a place are left out. */
export const toMarks = (purchases: Purchase[], merchants: Merchant[], tip: (purchase: Purchase, merchant: Merchant) => ReactNode): JourneyMark[] =>
  purchases.flatMap((purchase) => {
    const merchant = merchants.find(({ id }) => id === purchase.merchantId);
    return merchant?.placeId ? [{ placeId: merchant.placeId, at: purchase.at, tip: tip(purchase, merchant) }] : [];
  });

/** One day at a time, the latest first. The places with the most time on that day are on top. */
export function JourneyCard({ title, description, spans, marks, placeName, legend, className }: {
  title: string;
  description: string;
  spans: JourneySpan[];
  marks: JourneyMark[];
  placeName: (id: number) => string;
  legend?: ReactNode;
  className?: string;
}) {
  const [chosen, setChosen] = useState<string>();
  const dayOf = (at: Date) => String(festivalDay(at).getTime());
  const days = [...new Set([...spans.map(({ from }) => from), ...marks.map(({ at }) => at)].map(dayOf))].sort((a, b) => Number(a) - Number(b));
  const day = days.find((day) => day === chosen) ?? days.at(-1);
  const [spansThen, marksThen] = [spans.filter(({ from }) => dayOf(from) === day), marks.filter(({ at }) => dayOf(at) === day)];
  const time = tally([
    ...spansThen.map(({ placeId, from, to, strength = 1 }) => [placeId, (to.getTime() - from.getTime()) * strength] as const),
    ...marksThen.map(({ placeId }) => [placeId, 0] as const),
  ]);
  return (
    <ChartCard
      title={title}
      description={description}
      className={className}
      tools={
        day !== undefined && days.length > 1 ? (
          <Choice label="Day" options={days.map((day) => ({ value: day, label: formatDay(new Date(Number(day))) }))} value={day} onChange={setChosen} />
        ) : undefined
      }
    >
      <Journey
        lanes={ranked(time).map(([id]) => ({ id, label: placeName(id) }))}
        spans={spansThen.map(({ placeId, ...span }) => ({ lane: placeId, ...span }))}
        marks={marksThen.map(({ placeId, ...mark }) => ({ lane: placeId, ...mark }))}
      />
      <p className="mt-3 flex items-center justify-end gap-x-5 text-xs text-muted-foreground">
        {legend}
        {marksThen.length > 0 && (
          <span className="flex items-center gap-2">
            <span aria-hidden className="size-2 rotate-45 bg-highlight" /> A payment
          </span>
        )}
      </p>
    </ChartCard>
  );
}
