import { useEffect, useRef } from "react";
import type { Readings } from "@/lib/events";
import { wantsCalm } from "@/lib/motion";
import { cn } from "@/lib/utils";

/** The API sends 60 seconds. The rest of them is for the lag and the steps that reach past the edges. */
const WINDOW_SECONDS = 50;
const STEP_SECONDS = 2;
/** Behind the newest reading, so a step is complete by the time it comes in on the right. */
const LAG_SECONDS = STEP_SECONDS * 2;
/** Readings in a step that fill at least this much of the height, so one bracelet doesn't look like a crowd. */
const LOWEST_PEAK = 8;

/** The last 50 seconds as a mountain ridge that moves along: the more readings came in, the higher it is. In the text color. */
export function LiveRidge({ readings, className }: { readings: Readings; className?: string }) {
  const canvas = useRef<HTMLCanvasElement>(null);
  const latest = useRef(readings);

  useEffect(() => {
    latest.current = readings;
  }, [readings]);

  useEffect(() => {
    let peak = LOWEST_PEAK;
    /** How far this computer's clock is ahead of the API's, in seconds. */
    let ahead = Infinity;

    function draw() {
      const element = canvas.current;
      const context = element?.getContext("2d");
      if (!element || !context) return;
      const { clientWidth: width, clientHeight: height } = element;
      const [pixelWidth, pixelHeight] = [width, height].map((side) => Math.round(side * devicePixelRatio)) as [number, number];
      if (element.width !== pixelWidth || element.height !== pixelHeight) Object.assign(element, { width: pixelWidth, height: pixelHeight });

      const { second, perSecond } = latest.current;
      const now = Date.now() / 1000;
      if (Math.abs(now - second - ahead) > STEP_SECONDS) ahead = now - second;
      const end = now - ahead - LAG_SECONDS;
      const first = Math.floor((end - WINDOW_SECONDS) / STEP_SECONDS) - 1;
      const counts = new Array<number>(WINDOW_SECONDS / STEP_SECONDS + 3).fill(0);
      perSecond.forEach((count, i) => {
        const step = Math.floor((second - perSecond.length + 1 + i) / STEP_SECONDS) - first;
        if (step in counts) counts[step]! += count;
      });
      peak += (Math.max(LOWEST_PEAK, ...counts) - peak) * 0.06;

      const line = new Path2D();
      counts.forEach((count, i) => {
        const at = (first + i + 0.5) * STEP_SECONDS;
        line.lineTo(width * (1 - (end - at) / WINDOW_SECONDS), height - 2 - Math.min(1, count / peak) * (height - 6));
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
      const id = setInterval(draw, STEP_SECONDS * 1000);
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
      <canvas ref={canvas} role="img" aria-label="Readings over the last 50 seconds" className="absolute inset-0 size-full" />
    </div>
  );
}
