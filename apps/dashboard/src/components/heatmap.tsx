import { useEffect, useRef } from "react";
import { CircleSlash } from "lucide-react";
import { cn } from "@/lib/utils";

export interface HeatPoint {
  id: number;
  name: string;
  lat: number;
  lon: number;
  people: number;
  online: boolean;
}

/** Page background to brand primary: one hue, brighter means more people. */
const RAMP = [
  [14, 16, 26],
  [33, 38, 66],
  [58, 66, 112],
  [98, 108, 165],
  [150, 161, 221],
] as const;

const GRID = { width: 160, height: 100 };
const PADDING = 0.14;
/** A little above centre, as labels hang below their dot. */
const MIDDLE = 0.46;
const SPREAD = 0.055;
/** Below 1 lifts the quiet places, so one packed stage doesn't black out the rest. */
const GAMMA = 0.7;

const rampCss = `linear-gradient(to right, ${RAMP.map((rgb) => `rgb(${rgb.join(" ")})`).join(", ")})`;

const percent = new Intl.NumberFormat("en", { style: "percent", maximumFractionDigits: 0 });

/** North up, true to scale, centred. Positions are fractions of the map's width and height. */
function project(points: HeatPoint[]): Map<number, { x: number; y: number }> {
  const lats = points.map((p) => p.lat);
  const lons = points.map((p) => p.lon);
  const mid = { lat: (Math.min(...lats) + Math.max(...lats)) / 2, lon: (Math.min(...lons) + Math.max(...lons)) / 2 };
  const lonScale = Math.cos((mid.lat * Math.PI) / 180);
  const aspect = GRID.width / GRID.height;
  const spanX = (Math.max(...lons) - Math.min(...lons)) * lonScale;
  const spanY = Math.max(...lats) - Math.min(...lats);
  const width = Math.max(spanX, spanY * aspect, 1e-6) / (1 - 2 * PADDING);
  return new Map(
    points.map((p) => [
      p.id,
      { x: 0.5 + ((p.lon - mid.lon) * lonScale) / width, y: MIDDLE - ((p.lat - mid.lat) / width) * aspect },
    ]),
  );
}

function colorAt(heat: number): [number, number, number] {
  const position = Math.min(Math.max(heat, 0), 1) * (RAMP.length - 1);
  const index = Math.min(Math.floor(position), RAMP.length - 2);
  const [from, to] = [RAMP[index] ?? RAMP[0], RAMP[index + 1] ?? RAMP[0]];
  const mix = (channel: 0 | 1 | 2) => from[channel] + (to[channel] - from[channel]) * (position - index);
  return [mix(0), mix(1), mix(2)];
}

function paint(canvas: HTMLCanvasElement, points: { x: number; y: number; people: number }[]) {
  const context = canvas.getContext("2d");
  if (!context) return;
  const { width, height } = GRID;
  const heat = Float32Array.from({ length: width * height }, (_, i) => {
    const x = ((i % width) + 0.5) / width;
    const y = (Math.floor(i / width) + 0.5) / height;
    return points.reduce((sum, p) => {
      const distance = Math.hypot(x - p.x, ((y - p.y) * height) / width);
      return sum + p.people * Math.exp(-(distance ** 2) / (2 * SPREAD ** 2));
    }, 0);
  });
  const peak = heat.reduce((a, b) => Math.max(a, b), 0) || 1;
  const image = context.createImageData(width, height);
  heat.forEach((value, i) => image.data.set([...colorAt((value / peak) ** GAMMA), 255], i * 4));
  context.putImageData(image, 0, 0);
}

export function Heatmap({ points }: { points: HeatPoint[] }) {
  const canvas = useRef<HTMLCanvasElement>(null);
  const positions = project(points);
  const placed = points.flatMap((point) => {
    const position = positions.get(point.id);
    return position ? [{ ...point, ...position }] : [];
  });
  const total = points.reduce((sum, p) => sum + p.people, 0);
  const signature = JSON.stringify(placed.map(({ x, y, people }) => ({ x, y, people })));

  useEffect(() => {
    if (canvas.current) paint(canvas.current, JSON.parse(signature));
  }, [signature]);

  return (
    <figure>
      <div className="relative aspect-[8/5] w-full">
        <canvas ref={canvas} width={GRID.width} height={GRID.height} aria-hidden className="size-full rounded-md border" />
        <ul>
          {placed.map((p) => (
            <li
              key={p.id}
              tabIndex={0}
              className="group absolute flex -translate-x-1/2 -translate-y-1 flex-col items-center gap-1 text-xs whitespace-nowrap outline-none hover:z-10 focus-visible:z-10"
              style={{ left: `${p.x * 100}%`, top: `${p.y * 100}%` }}
            >
              <span aria-hidden className="size-2 rounded-full bg-foreground ring-2 ring-background" />
              <span className="flex items-center gap-1 rounded-md border bg-card px-1.5 py-0.5 group-focus-visible:ring-2 group-focus-visible:ring-ring">
                <span className="text-muted-foreground">{p.name}</span>
                <span className="font-semibold tabular-nums">{p.people.toLocaleString("en")}</span>
                {!p.online && <CircleSlash role="img" aria-label="Basestation offline" className="size-3 text-muted-foreground" />}
              </span>
              <div
                role="tooltip"
                className={cn(
                  "pointer-events-none absolute bottom-full z-10 mb-1 hidden rounded-md border bg-popover px-2.5 py-1.5 shadow-lg group-hover:block group-focus-visible:block",
                  p.x < 0.2 ? "left-0" : p.x > 0.8 ? "right-0" : "left-1/2 -translate-x-1/2",
                )}
              >
                <span className="font-semibold">{p.name}</span>{" "}
                <span className="text-muted-foreground">
                  {percent.format(total === 0 ? 0 : p.people / total)} of people on the map{!p.online && ", basestation offline"}
                </span>
              </div>
            </li>
          ))}
        </ul>
      </div>
      <figcaption className="mt-3 flex items-center justify-end gap-2 text-xs text-muted-foreground">
        Fewer people
        <span aria-hidden className="h-2 w-28 rounded-sm border" style={{ background: rampCss }} />
        More
      </figcaption>
    </figure>
  );
}
