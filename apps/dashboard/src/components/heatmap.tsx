import { useEffect, useRef, type ReactNode } from "react";
import { aspectOf, MapSurface, PlaceMarks, type PlaceMark } from "@/components/festival-map";
import type { FestivalMap } from "@/lib/festival-map";
import { wantsCalm } from "@/lib/motion";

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
const GLIDE_MS = 900;

const rampCss = `linear-gradient(to right, transparent, rgb(${HEAT_RGB.join(" ")} / ${MAX_OPACITY}))`;

/** How much of a place's heat reaches each cell. */
function spreadOf({ x, y }: { x: number; y: number }, width: number, height: number): Float32Array {
  const spread = SPREAD * Math.sqrt(width * height);
  return Float32Array.from({ length: width * height }, (_, i) => {
    const distance = Math.hypot((i % width) + 0.5 - x * width, Math.floor(i / width) + 0.5 - y * height);
    return Math.exp(-(distance ** 2) / (2 * spread ** 2));
  });
}

function paint(canvas: HTMLCanvasElement, sources: { spread: Float32Array; heat: number }[]) {
  const context = canvas.getContext("2d");
  if (!context) return;
  const field = new Float32Array(canvas.width * canvas.height);
  for (const { spread, heat } of sources) spread.forEach((share, i) => (field[i]! += share * heat));
  const peak = field.reduce((a, b) => Math.max(a, b), 0) || 1;
  const image = context.createImageData(canvas.width, canvas.height);
  const [red, green, blue] = HEAT_RGB;
  field.forEach((value, i) => {
    image.data[i * 4] = red;
    image.data[i * 4 + 1] = green;
    image.data[i * 4 + 2] = blue;
    image.data[i * 4 + 3] = (value / peak) ** GAMMA * MAX_OPACITY * 255;
  });
  context.putImageData(image, 0, 0);
}

/** Heat glides to its new value. Children go on the map, under the names of the places. */
export function Heatmap({ map, points, legend, around, children }: {
  map: FestivalMap | null;
  points: HeatPoint[];
  legend: [less: string, more: string];
  around?: string;
  children?: ReactNode;
}) {
  const canvas = useRef<HTMLCanvasElement>(null);
  const shown = useRef<ReadonlyMap<number, number>>(new Map());
  const aspect = aspectOf(map);
  const signature = JSON.stringify(points.map(({ id, x, y, heat }) => ({ id, x, y, heat })));

  useEffect(() => {
    const element = canvas.current;
    if (!element) return;
    const targets = JSON.parse(signature) as Pick<HeatPoint, "id" | "x" | "y" | "heat">[];
    const sources = targets.map((target) => ({
      ...target,
      from: shown.current.get(target.id) ?? 0,
      spread: spreadOf(target, element.width, element.height),
    }));
    const began = performance.now();
    let frame = requestAnimationFrame(function glide(now) {
      const passed = wantsCalm() ? 1 : Math.min(1, Math.max(0, (now - began) / GLIDE_MS));
      const share = 1 - (1 - passed) ** 3;
      const heats = sources.map(({ id, spread, from, heat }) => ({ id, spread, heat: from + (heat - from) * share }));
      shown.current = new Map(heats.map(({ id, heat }) => [id, heat]));
      paint(element, heats);
      if (passed < 1) frame = requestAnimationFrame(glide);
    });
    return () => cancelAnimationFrame(frame);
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
        {children}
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
