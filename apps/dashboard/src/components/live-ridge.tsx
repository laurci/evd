import { useEffect, useRef } from "react";
import { useLiveEvents } from "@/lib/events";
import { wantsCalm } from "@/lib/motion";
import { cn } from "@/lib/utils";

const WINDOW_MS = 60_000;
const STEP_MS = 2_000;
/** Updates per step that fill at least this much of the height, so a quiet minute doesn't look like a storm. */
const LOWEST_PEAK = 4;

/** The last minute as a mountain ridge that moves along: the more updates came in, the higher it is. In the text color. */
export function LiveRidge({ className }: { className?: string }) {
  const { arrivals } = useLiveEvents();
  const canvas = useRef<HTMLCanvasElement>(null);
  const latest = useRef(arrivals);

  useEffect(() => {
    latest.current = arrivals;
  }, [arrivals]);

  useEffect(() => {
    let peak = LOWEST_PEAK;

    function draw() {
      const element = canvas.current;
      const context = element?.getContext("2d");
      if (!element || !context) return;
      const { clientWidth: width, clientHeight: height } = element;
      const [pixelWidth, pixelHeight] = [width, height].map((side) => Math.round(side * devicePixelRatio)) as [number, number];
      if (element.width !== pixelWidth || element.height !== pixelHeight) Object.assign(element, { width: pixelWidth, height: pixelHeight });

      // One step behind, so a step is complete by the time it comes in on the right.
      const end = Date.now() - STEP_MS;
      const first = Math.floor((end - WINDOW_MS) / STEP_MS) - 1;
      const counts = new Array<number>(WINDOW_MS / STEP_MS + 3).fill(0);
      for (const at of latest.current) {
        const step = Math.floor(at / STEP_MS) - first;
        if (step in counts) counts[step] = (counts[step] ?? 0) + 1;
      }
      peak += (Math.max(LOWEST_PEAK, ...counts) - peak) * 0.06;

      const line = new Path2D();
      counts.forEach((count, i) => {
        const at = (first + i + 0.5) * STEP_MS;
        line.lineTo(width * (1 - (end - at) / WINDOW_MS), height - 2 - Math.min(1, count / peak) * (height - 6));
      });
      const below = new Path2D(line);
      below.lineTo(width * 2, height);
      below.lineTo(-width, height);

      const { color } = getComputedStyle(element);
      const fade = context.createLinearGradient(0, 0, 0, height);
      fade.addColorStop(0, color);
      fade.addColorStop(1, "transparent");
      context.setTransform(devicePixelRatio, 0, 0, devicePixelRatio, 0, 0);
      context.clearRect(0, 0, width, height);
      context.globalAlpha = 0.3;
      context.fillStyle = fade;
      context.fill(below);
      context.globalAlpha = 1;
      context.strokeStyle = color;
      context.lineWidth = 2;
      context.lineJoin = "round";
      context.stroke(line);
    }

    if (wantsCalm()) {
      draw();
      const id = setInterval(draw, STEP_MS);
      return () => clearInterval(id);
    }
    let frame = requestAnimationFrame(function next() {
      draw();
      frame = requestAnimationFrame(next);
    });
    return () => cancelAnimationFrame(frame);
  }, []);

  return (
    <div className={cn("relative", className)}>
      <canvas ref={canvas} role="img" aria-label="Updates over the last minute" className="absolute inset-0 size-full" />
    </div>
  );
}
