import { api } from "@/lib/api";

export interface FestivalMap {
  /** A data URL, so a script in an uploaded SVG never runs on this origin. */
  src: string;
  /** Width divided by height. */
  aspect: number;
}

/** A position on the map, as fractions of its width and height from the top left. */
export interface Point {
  x: number;
  y: number;
}

/** The API takes messages of up to 4 MiB. */
export const MAX_SVG_BYTES = 4_000_000;

const SVG_NAMESPACE = "http://www.w3.org/2000/svg";

function aspectOf(svg: Element): number {
  const length = (name: string) => {
    const value = svg.getAttribute(name) ?? "";
    return value.trim().endsWith("%") ? NaN : parseFloat(value);
  };
  const [, , boxWidth = NaN, boxHeight = NaN] = (svg.getAttribute("viewBox") ?? "").trim().split(/[\s,]+/).map(Number);
  const own = length("width") / length("height");
  return own > 0 && Number.isFinite(own) ? own : boxWidth / boxHeight;
}

/** Null if it isn't an SVG that has a size. */
export function readSvg(svg: string): FestivalMap | null {
  const doc = new DOMParser().parseFromString(svg, "image/svg+xml");
  const root = doc.documentElement;
  if (root.localName !== "svg" || root.namespaceURI !== SVG_NAMESPACE || doc.querySelector("parsererror")) return null;
  const aspect = aspectOf(root);
  if (!(aspect > 0 && Number.isFinite(aspect))) return null;
  return { src: `data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}`, aspect };
}

export async function loadMap(): Promise<FestivalMap | null> {
  const { map } = await api.places.map({});
  return map ? readSvg(map.svg) : null;
}

/** Resolves to what's wrong with the file, or null once it is saved. */
export async function uploadMap(file: File): Promise<string | null> {
  if (file.size > MAX_SVG_BYTES) return "This file is bigger than 4 MB. Simplify the drawing or shrink its images, then try again.";
  let svg: string;
  try {
    svg = await file.text();
  } catch {
    return "Couldn't read this file. Check that it's still there, then pick it again.";
  }
  const map = readSvg(svg);
  if (!map) return "This isn't an SVG with a size. Export it as SVG again, with a width and height or a viewBox.";
  const image = new Image();
  image.src = map.src;
  try {
    await image.decode();
  } catch {
    return "The browser can't draw this SVG. Export it again and try once more.";
  }
  try {
    await api.places.uploadMap({ svg });
  } catch {
    return "Couldn't upload the map. Check your connection and try again.";
  }
  return null;
}
