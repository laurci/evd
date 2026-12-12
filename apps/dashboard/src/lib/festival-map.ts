import { useCallback } from "react";
import { MapFormat } from "@evd/sdk";
import { api } from "@/lib/api";
import { useFestivals } from "@/lib/festivals";
import { useReloadable } from "@/lib/use-api";

export interface FestivalMap {
  /** A data URL, so a script in an uploaded SVG never runs on this origin. */
  src: string;
  /** Width divided by height. */
  aspect: number;
  /** The drawing itself, if it is one. Only for reading shapes from: it can carry scripts, so it never goes in the page. */
  svg?: string;
}

const BLANK_ASPECT = 8 / 5;

export const aspectOf = (map: FestivalMap | null) => map?.aspect ?? BLANK_ASPECT;

/** A position on the map, as fractions of its width and height from the top left. */
export interface Point {
  x: number;
  y: number;
}

/** The API takes messages of up to 4 MiB. */
const MAX_BYTES = 4_000_000;

const MIME_TYPES = new Map([
  [MapFormat.SVG, "image/svg+xml"],
  [MapFormat.PNG, "image/png"],
  [MapFormat.JPEG, "image/jpeg"],
  [MapFormat.WEBP, "image/webp"],
]);

/** For a file input. */
export const MAP_FILES = [".svg", ".png", ".jpg", ".jpeg", ".webp", ...MIME_TYPES.values()].join();

const SVG_NAMESPACE = "http://www.w3.org/2000/svg";

function svgAspect(svg: Element): number {
  const length = (name: string) => {
    const value = svg.getAttribute(name) ?? "";
    return value.trim().endsWith("%") ? NaN : parseFloat(value);
  };
  const [, , boxWidth = NaN, boxHeight = NaN] = (svg.getAttribute("viewBox") ?? "").trim().split(/[\s,]+/).map(Number);
  const own = length("width") / length("height");
  return own > 0 && Number.isFinite(own) ? own : boxWidth / boxHeight;
}

/** Null if it isn't an SVG that has a size. */
function readSvg(svg: string): FestivalMap | null {
  const doc = new DOMParser().parseFromString(svg, "image/svg+xml");
  const root = doc.documentElement;
  if (root.localName !== "svg" || root.namespaceURI !== SVG_NAMESPACE || doc.querySelector("parsererror")) return null;
  const aspect = svgAspect(root);
  if (!(aspect > 0 && Number.isFinite(aspect))) return null;
  return { src: `data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}`, aspect, svg };
}

async function readPhoto(file: Blob): Promise<FestivalMap | null> {
  const src = await new Promise<string>((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => resolve(reader.result as string);
    reader.onerror = () => reject(reader.error);
    reader.readAsDataURL(file);
  });
  const photo = await draw(src);
  return photo && { src, aspect: photo.naturalWidth / photo.naturalHeight };
}

/** Null if the browser can't. */
async function draw(src: string): Promise<HTMLImageElement | null> {
  const image = new Image();
  image.src = src;
  return image.decode().then(
    () => image,
    () => null,
  );
}

/** The photo as a JPEG that is small enough to upload. */
async function shrink(photo: HTMLImageElement): Promise<Blob | null> {
  for (const longestSide of [4000, 3000, 2000]) {
    const scale = Math.min(1, longestSide / Math.max(photo.naturalWidth, photo.naturalHeight));
    const canvas = document.createElement("canvas");
    canvas.width = Math.round(photo.naturalWidth * scale);
    canvas.height = Math.round(photo.naturalHeight * scale);
    const context = canvas.getContext("2d");
    if (!context) return null;
    context.fillStyle = "white";
    context.fillRect(0, 0, canvas.width, canvas.height);
    context.drawImage(photo, 0, 0, canvas.width, canvas.height);
    const jpeg = await new Promise<Blob | null>((resolve) => canvas.toBlob(resolve, "image/jpeg", 0.85));
    if (jpeg && jpeg.size <= MAX_BYTES) return jpeg;
  }
  return null;
}

async function loadMap(festivalId: number): Promise<FestivalMap | null> {
  const { map } = await api.places.map({ festivalId });
  const type = map && MIME_TYPES.get(map.format);
  if (!type) return null;
  const file = new Blob([new Uint8Array(map.image)], { type });
  return map.format === MapFormat.SVG ? readSvg(await file.text()) : readPhoto(file);
}

/** The current event's map. */
export function useFestivalMap() {
  const { id } = useFestivals().current;
  return useReloadable(useCallback(() => loadMap(id), [id]), { every30s: "until-loaded" });
}

/** Resolves to what's wrong with the file, or null once it is saved. */
export async function uploadMap(file: File, festivalId: number): Promise<string | null> {
  if (![...MIME_TYPES.values()].includes(file.type)) return "The map has to be an SVG, PNG, JPEG or WebP file.";
  const isSvg = file.type === MIME_TYPES.get(MapFormat.SVG);
  if (isSvg && file.size > MAX_BYTES) {
    return "This SVG is bigger than 4 MB. Simplify the drawing or shrink its images, then try again.";
  }
  let map: FestivalMap | null;
  try {
    map = isSvg ? readSvg(await file.text()) : await readPhoto(file);
  } catch {
    return "Couldn't read this file. Check that it's still there, then pick it again.";
  }
  if (isSvg && !map) return "This isn't an SVG with a size. Export it as SVG again, with a width and height or a viewBox.";
  const drawn = map && (await draw(map.src));
  if (!drawn) return "The browser can't open this image. Export it again and try once more.";
  const image = file.size > MAX_BYTES ? await shrink(drawn) : file;
  if (!image) return "Couldn't make this photo small enough. Save it under 4 MB and try again.";
  try {
    await api.places.uploadMap({ image: new Uint8Array(await image.arrayBuffer()), festivalId });
  } catch {
    return "Couldn't upload the map. Check your connection, and that the file wasn't just renamed to this type, then try again.";
  }
  return null;
}
