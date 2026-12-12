import { Color, type Shape, type ShapePath, ShapeUtils, SRGBColorSpace, Vector2 } from "three";
import { SVGLoader } from "three/addons/loaders/SVGLoader.js";
import { aspectOf, type FestivalMap, type Point } from "@/lib/festival-map";

/** An area on the ground: a filled outline, or a line of this width. In world units, with y as the depth. */
export interface Area {
  points: Vector2[];
  width?: number;
}

/** Something solid with an upright wall around it. */
export interface Block {
  shape: Shape;
  outline: Vector2[];
  height: number;
  /** A tent roof instead of a flat one. */
  pitched: boolean;
  color: Color;
}

/** Something that stands on one spot. */
export interface Upright {
  at: Vector2;
  radius: number;
  height: number;
  color: Color;
}

/** A line of posts with a beam on top. */
export interface Gate {
  points: Vector2[];
  width: number;
  height: number;
  color: Color;
}

/** The festival as objects instead of a picture. The whole map is as big as a square with sides of 1000. */
export interface MapModel {
  width: number;
  height: number;
  /** The whole drawing, as a data URL. */
  drawing: string;
  /** Only what is flat, as a data URL. */
  ground: string;
  blocks: Block[];
  pines: Upright[];
  trees: Upright[];
  tents: Upright[];
  gates: Gate[];
  water: Area[];
  /** Where people walk. */
  paths: Area[];
}

type Kind = "block" | "tree" | "tent" | "gate" | "water" | "path" | "flat" | "gone";

/** What someone called a layer, group or shape decides over what it looks like. */
const NAMES: [RegExp, Kind][] = [
  [/tree|forest|wood|bush/i, "tree"],
  [/water|river|lake|pond|sea\b/i, "water"],
  [/path|road|street|walk|trail/i, "path"],
  [/gate|entrance|fence/i, "gate"],
  [/tent|camp/i, "tent"],
  [/building|house|stage|block|bar\b|shop|booth|wall|toilet/i, "block"],
  [/ground|grass|flat|decor|background/i, "flat"],
];

/** All of these are in world units, where the map is as big as a square with sides of 1000. */
const DETAIL = 5;
const PATH_WIDTH = 15;
const GATE_WIDTH = 5;
const GATE_LENGTH = 160;
const GATE_HEIGHT = 44;
const TREE_RADIUS = 24;
const PATCH_AREA = 24_000;
/** Of a pier or a raft. Too low to be in the way. */
const DECK_HEIGHT = 5;
/** Shapes that fill less of their box than this are low, such as airplanes. */
const SPINDLY = 0.5;

interface Outline {
  points: Vector2[];
  area: number;
  length: number;
  center: Vector2;
  long: number;
  short: number;
  /** The share of the tightest box around it that it fills: 1 for a rectangle, 0.79 for a circle, 0.5 for a triangle. */
  fill: number;
  corners: Vector2[];
}

interface Drawn {
  node: Element;
  path: ShapePath;
  outlines: Outline[];
  area: number;
  filled: boolean;
  color: Color;
  opacity: number;
  /** Of the line, if it has one. */
  width: number;
  kind: Kind;
}

/** Fewer points for the same line: those that stick out less than `tolerance` are dropped. */
export function simplify(points: Vector2[], tolerance: number): Vector2[] {
  const [first, last] = [points[0], points.at(-1)];
  if (!first || !last || points.length < 3) return points;
  const along = last.clone().sub(first);
  let [farthest, most] = [0, tolerance];
  points.forEach((point, i) => {
    const off = point.clone().sub(first);
    const distance = along.lengthSq() === 0 ? off.length() : Math.abs(along.cross(off)) / along.length();
    if (distance > most) [farthest, most] = [i, distance];
  });
  if (farthest === 0) return [first, last];
  return [...simplify(points.slice(0, farthest + 1), tolerance).slice(0, -1), ...simplify(points.slice(farthest), tolerance)];
}

/** The tightest box around it, at whatever angle. */
function boxOf(points: Vector2[]): { long: number; short: number } {
  let best = { long: 0, short: 0, area: Infinity };
  for (let degrees = 0; degrees < 90; degrees += 3) {
    const [cos, sin] = [Math.cos((degrees * Math.PI) / 180), Math.sin((degrees * Math.PI) / 180)];
    let [left, right, top, bottom] = [Infinity, -Infinity, Infinity, -Infinity];
    for (const { x, y } of points) {
      const [u, v] = [x * cos + y * sin, y * cos - x * sin];
      [left, right, top, bottom] = [Math.min(left, u), Math.max(right, u), Math.min(top, v), Math.max(bottom, v)];
    }
    const [width, height] = [right - left, bottom - top];
    if (width * height < best.area) best = { long: Math.max(width, height), short: Math.min(width, height), area: width * height };
  }
  return best;
}

function outlineOf(points: Vector2[]): Outline {
  const area = Math.abs(ShapeUtils.area(points));
  const { long, short } = boxOf(points);
  const center = new Vector2();
  for (const point of points) center.add(point);
  center.divideScalar(points.length);
  const closed = points.length > 2 && points[0]!.distanceTo(points.at(-1)!) < 0.01 ? points.slice(0, -1) : points;
  // Cut at the point farthest from the center, so that no corner is lost at the seam.
  const start = closed.reduce((far, p, i) => (p.distanceTo(center) > closed[far]!.distanceTo(center) ? i : far), 0);
  const ring = [...closed.slice(start), ...closed.slice(0, start + 1)];
  return {
    points: closed,
    area,
    length: points.slice(1).reduce((sum, p, i) => sum + p.distanceTo(points[i]!), 0),
    center,
    long,
    short,
    fill: area / Math.max(1e-6, long * short),
    corners: simplify(ring, long * 0.06).slice(0, -1),
  };
}

function contains({ points }: Outline, { x, y }: Vector2): boolean {
  let inside = false;
  points.forEach((a, i) => {
    const b = points.at(i - 1)!;
    if (a.y > y !== b.y > y && x < ((b.x - a.x) * (y - a.y)) / (b.y - a.y) + a.x) inside = !inside;
  });
  return inside;
}

function namedKind(node: Element): Kind | undefined {
  for (let at: Element | null = node; at && at.localName !== "svg"; at = at.parentElement) {
    const names = [at.id, at.getAttribute("class"), at.getAttribute("inkscape:label"), at.getAttribute("data-name")].join(" ");
    const named = NAMES.find(([pattern]) => pattern.test(names));
    if (named) return named[1];
  }
  return undefined;
}

function hsl(color: Color) {
  const { h, s, l } = color.getHSL({ h: 0, s: 0, l: 0 }, SRGBColorSpace);
  return { hue: h * 360, saturation: s, lightness: l };
}

const isGreen = (color: Color) => {
  const { hue, saturation } = hsl(color);
  return hue > 65 && hue < 156 && saturation > 0.08;
};

const isBlue = (color: Color) => {
  const { hue, saturation, lightness } = hsl(color);
  return hue > 180 && hue < 222 && saturation > 0.2 && lightness > 0.28;
};

/** Grass, sand, snow and pavement. */
const isGroundLike = (color: Color) => {
  const { hue, saturation, lightness } = hsl(color);
  return isGreen(color) || (lightness > 0.72 && (saturation < 0.12 || (hue > 20 && hue < 70)));
};

/** What a shape is, as far as the shape alone can tell. */
function lookedKind({ filled, outlines, color, opacity, width, area }: Omit<Drawn, "kind">, mapArea: number): Kind {
  const [first] = outlines;
  if (!first || opacity === 0) return "gone";
  const { lightness } = hsl(color);
  if (!filled) {
    const length = outlines.reduce((sum, outline) => sum + outline.length, 0);
    if (width > DETAIL && isBlue(color)) return "water";
    if (width >= PATH_WIDTH) return "path";
    const isFrame = outlines.every((outline) => outline.length < GATE_LENGTH && outline.points.length > 2 && outline.points.length < 8);
    return width >= GATE_WIDTH && length < GATE_LENGTH * 4 && isFrame ? "gate" : "flat";
  }
  if (opacity < 0.5) return lightness < 0.1 ? "gone" : "flat";
  const typical = outlines[Math.floor(outlines.length / 2)]!;
  const radius = typical.long / 2;
  if (radius < DETAIL) return "flat";
  if (area > mapArea * 0.6) return "flat";
  const isTriangle = typical.corners.length === 3;
  const isRound = typical.long < typical.short * 1.15 && typical.fill > 0.74 && typical.fill < 0.84;
  if (radius < TREE_RADIUS && isGreen(color) && (isTriangle || isRound)) return "tree";
  if (radius < TREE_RADIUS && isTriangle) return "tent";
  if (isBlue(color) && (typical.fill < 0.88 || typical.area > PATCH_AREA)) return "water";
  if (typical.area > PATCH_AREA || (isGroundLike(color) && typical.fill < 0.88)) return "flat";
  return "block";
}

/** What shapes are, seen together: cars on a parking lot, the back wall of a stage, the light side of a tree. */
function settle(drawn: Drawn[]): { heights: Map<Drawn, number>; decks: Set<Drawn>; pitched: Set<Drawn> } {
  const heights = new Map<Drawn, number>();
  const decks = new Set<Drawn>();
  const pitched = new Set<Drawn>();
  const blocks = drawn.filter(({ kind, outlines }) => kind === "block" && outlines.length === 1);
  const trees = drawn.filter(({ kind }) => kind === "tree");

  for (const block of blocks) {
    const [outline] = block.outlines as [Outline];
    const on = blocks.filter((other) => other !== block && other.area < outline.area && contains(outline, other.outlines[0]!.center));
    if (on.length >= 3) block.kind = "flat";
    const wall = on.find(({ outlines: [strip] }) => strip!.long > strip!.short * 5 && strip!.long > outline.long * 0.7);
    if (!wall) continue;
    heights.set(block, Math.max(DECK_HEIGHT * 1.6, outline.long * 0.04));
    for (const other of blocks) {
      const isBeside = other.outlines[0]!.center.distanceTo(outline.center) < outline.long * 0.75 && other.area < outline.area * 0.4;
      if (other === wall || isBeside) heights.set(other, outline.long * (other === wall ? 0.4 : 0.34));
    }
  }

  const lakes = drawn.filter(({ kind, filled }) => kind === "water" && filled).flatMap(({ outlines }) => outlines);
  for (const block of blocks) {
    if (block.kind !== "block" || heights.has(block) || !lakes.some((lake) => contains(lake, block.outlines[0]!.center))) continue;
    heights.set(block, DECK_HEIGHT);
    decks.add(block);
  }

  const plates = blocks.filter(({ kind }) => kind === "block");
  for (const item of drawn) {
    const [outline] = item.outlines;
    if (!outline || heights.has(item)) continue;
    const under = plates.find((block) => block !== item && block.area > item.area && contains(block.outlines[0]!, outline.center));
    if (under && (item.kind === "block" || item.kind === "tent")) item.kind = "flat";
    if (under && !item.filled && item.outlines.length === 2 && under.outlines[0]!.long < under.outlines[0]!.short * 1.2) {
      const crosses = item.outlines.every(({ center }) => center.distanceTo(under.outlines[0]!.center) < under.outlines[0]!.long * 0.1);
      if (crosses) pitched.add(under);
    }
    const isOnTree = ({ center, long }: Outline) =>
      trees.some((tree) => tree !== item && tree.outlines.some((crown) => crown.long > long && contains(crown, center)));
    if (item.filled && item.outlines.length > 5 && item.outlines.slice(0, 5).every(isOnTree)) item.kind = "gone";
  }
  return { heights, decks, pitched };
}

const svgUrl = (root: Element) => `data:image/svg+xml;charset=utf-8,${encodeURIComponent(new XMLSerializer().serializeToString(root))}`;

/** Reads the objects off the drawing. Photos have none. */
export function readMapModel(map: FestivalMap | null): MapModel {
  const aspect = aspectOf(map);
  const [width, height] = [1000 * Math.sqrt(aspect), 1000 / Math.sqrt(aspect)];
  const model: MapModel = {
    width,
    height,
    drawing: map?.src ?? "",
    ground: map?.src ?? "",
    blocks: [],
    pines: [],
    trees: [],
    tents: [],
    gates: [],
    water: [],
    paths: [],
  };
  if (!map?.svg) return model;

  const { paths } = new SVGLoader().parse(map.svg);
  const root = (paths[0]?.userData?.node as Element | undefined)?.ownerDocument.documentElement;
  if (!root) return model;
  const own = [root.getAttribute("width"), root.getAttribute("height")].map((side) => parseFloat(side ?? ""));
  const view = (root.getAttribute("viewBox") ?? `0 0 ${own.join(" ")}`).trim().split(/[\s,]+/).map(Number);
  const [left, top, viewWidth, viewHeight] = view as [number, number, number, number];
  const scale = Math.min(width / viewWidth, height / viewHeight);
  const origin = new Vector2((width - viewWidth * scale) / 2 - left * scale, (height - viewHeight * scale) / 2 - top * scale);
  const toWorld = (point: Vector2) => point.clone().multiplyScalar(scale).add(origin);

  const drawn = paths.flatMap((path): Drawn[] => {
    const { node, style } = path.userData as { node: Element; style: Record<string, string | number> };
    const outlines = path.subPaths.map((sub) => outlineOf(sub.getPoints(8).map(toWorld))).filter(({ points }) => points.length > 1);
    const area = outlines.reduce((sum, outline) => sum + outline.area, 0);
    const filled = style.fill !== undefined && style.fill !== "none" && style.fill !== "transparent" && area > 1;
    const paint = String((filled ? style.fill : style.stroke) ?? "none");
    if (paint === "none" || paint === "transparent") return [];
    const isPlain = !paint.startsWith("url");
    const opacity = Number(style.opacity ?? 1) * Number((filled ? style.fillOpacity : style.strokeOpacity) ?? 1);
    const item = {
      node,
      path,
      outlines,
      area,
      filled,
      color: new Color().setStyle(isPlain ? paint : "#888", SRGBColorSpace),
      opacity,
      width: Number(style.strokeWidth ?? 1) * scale,
    };
    return [{ ...item, kind: !isPlain ? "flat" : (namedKind(node) ?? lookedKind(item, width * height)) }];
  });
  const { heights, decks, pitched } = settle(drawn);

  for (const item of drawn) {
    const { outlines, color } = item;
    switch (item.kind) {
      case "block":
        for (const shape of SVGLoader.createShapes(item.path)) {
          const move = (points: Vector2[]) => points.map(toWorld);
          const { shape: outer, holes } = shape.extractPoints(8);
          shape.curves = [];
          shape.setFromPoints(move(outer));
          shape.holes.forEach((hole, i) => {
            hole.curves = [];
            hole.setFromPoints(move(holes[i]!));
          });
          const outline = outlineOf(move(outer));
          const slope = outline.fill < SPINDLY ? 0.16 : 0.8;
          const height = heights.get(item) ?? Math.min(60, Math.max(5, outline.short * slope));
          if (decks.has(item)) model.paths.push({ points: outline.points });
          model.blocks.push({ shape, outline: outline.points, height, pitched: pitched.has(item), color });
        }
        break;
      case "tree":
      case "tent":
        for (const { points, corners, center, long } of outlines) {
          const bottom = Math.max(...points.map(({ y }) => y));
          // A triangle is a drawing from the front: it stands on its bottom edge.
          if (corners.length === 3) {
            const upright = { at: new Vector2(center.x, bottom), radius: long * 0.42, height: long * (item.kind === "tree" ? 1.9 : 0.95), color };
            (item.kind === "tree" ? model.pines : model.tents).push(upright);
          } else {
            model[item.kind === "tree" ? "trees" : "tents"].push({ at: center, radius: long / 2, height: long * 1.5, color });
          }
        }
        break;
      case "gate":
        for (const { points } of outlines) model.gates.push({ points, width: item.width, height: GATE_HEIGHT, color });
        break;
      case "water":
      case "path":
        for (const { points } of outlines) {
          (item.kind === "water" ? model.water : model.paths).push(item.filled ? { points } : { points, width: item.width });
        }
        break;
      case "flat":
      case "gone":
        break;
    }
  }

  root.setAttribute("width", String(viewWidth));
  root.setAttribute("height", String(viewHeight));
  model.drawing = svgUrl(root);
  const isRaised = new Set<Kind>(["block", "tree", "tent", "gate", "gone"]);
  const standing = new Set(drawn.filter(({ kind }) => !isRaised.has(kind)).map(({ node }) => node));
  for (const { node, kind } of drawn) if (isRaised.has(kind) && !standing.has(node)) node.remove();
  model.ground = svgUrl(root);
  return model;
}

/** Where a place is in the world. */
export const locate = ({ width, height }: Pick<MapModel, "width" | "height">, { x, y }: Point) => new Vector2(x * width, y * height);
