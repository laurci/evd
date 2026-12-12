import { useEffect, useRef } from "react";
import { aspectOf, MapSurface, PlaceMarks, type PlaceMark } from "@/components/festival-map";
import type { FestivalMap } from "@/lib/festival-map";

export interface HeatPoint extends PlaceMark {
  heat: number;
}

/** The same orange whatever the event's colors, more opaque where there's more heat. */
const HEAT_RGB = [224, 131, 60] as const;
const MAX_OPACITY = 0.9;

const CELLS = 16_000;
/** As a fraction of the side of a square as big as the map. */
const SPREAD = 0.07;
/** Below 1 lifts the quiet places, so one packed stage doesn't black out the rest. */
const GAMMA = 0.7;

const rampCss = `linear-gradient(to right, transparent, rgb(${HEAT_RGB.join(" ")} / ${MAX_OPACITY}))`;

function paint(canvas: HTMLCanvasElement, points: { x: number; y: number; heat: number }[]) {
  const context = canvas.getContext("2d");
  if (!context) return;
  const { width, height } = canvas;
  const spread = SPREAD * Math.sqrt(width * height);
  const field = Float32Array.from({ length: width * height }, (_, i) => {
    const x = (i % width) + 0.5;
    const y = Math.floor(i / width) + 0.5;
    return points.reduce((sum, p) => {
      const distance = Math.hypot(x - p.x * width, y - p.y * height);
      return sum + p.heat * Math.exp(-(distance ** 2) / (2 * spread ** 2));
    }, 0);
  });
  const peak = field.reduce((a, b) => Math.max(a, b), 0) || 1;
  const image = context.createImageData(width, height);
  field.forEach((value, i) => image.data.set([...HEAT_RGB, (value / peak) ** GAMMA * MAX_OPACITY * 255], i * 4));
  context.putImageData(image, 0, 0);
}

export function Heatmap({ map, points, legend, around }: {
  map: FestivalMap | null;
  points: HeatPoint[];
  legend: [less: string, more: string];
  around?: string;
}) {
  const canvas = useRef<HTMLCanvasElement>(null);
  const aspect = aspectOf(map);
  const signature = JSON.stringify(points.map(({ x, y, heat }) => ({ x, y, heat })));

  useEffect(() => {
    if (canvas.current) paint(canvas.current, JSON.parse(signature));
  }, [signature, aspect]);

  return (
    <figure>
      <MapSurface map={map} muted around={around}>
        <canvas
          ref={canvas}
          width={Math.max(1, Math.round(Math.sqrt(CELLS * aspect)))}
          height={Math.max(1, Math.round(Math.sqrt(CELLS / aspect)))}
          aria-hidden
          className="absolute inset-0 size-full rounded-md"
        />
        <PlaceMarks places={points} />
      </MapSurface>
      <figcaption className="mt-3 flex items-center justify-end gap-2 text-xs text-muted-foreground">
        {legend[0]}
        <span aria-hidden className="h-2 w-28 rounded-sm border" style={{ background: rampCss }} />
        {legend[1]}
      </figcaption>
    </figure>
  );
}
