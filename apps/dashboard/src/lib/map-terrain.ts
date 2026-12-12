import { Vector2 } from "three";
import { type Area, type MapModel, simplify } from "@/lib/map-model";

/** In world units. */
const CELL = 5;
/** How far from a basestation most of the people it hears are. */
const SPREAD = 66;
const REACH = SPREAD * 3;
/** How much of the signal is lost per unit of what it goes through. */
const LOST_IN_BLOCK = 0.05;
const LOST_IN_TREE = 0.014;

/** What a step costs, for someone who'd rather stay on a path. */
const COST = { path: 1, pathEdge: 1.8, open: 4, tree: 9, water: 50, block: 70 };
/** Routes that share a stretch of path should be drawn on top of each other. */
const USED = 0.75;

/** What's where on the map, as a grid. */
export interface Terrain {
  columns: number;
  rows: number;
  model: MapModel;
  /** The share of each cell that is covered by it. */
  block: Float32Array;
  tree: Float32Array;
  water: Float32Array;
  cost: Float32Array;
  routes: Map<string, Vector2[]>;
}

export function trace(context: CanvasRenderingContext2D, { points, width }: Area) {
  context.beginPath();
  for (const { x, y } of points) context.lineTo(x, y);
  if (width === undefined) {
    context.fill();
    return;
  }
  context.lineWidth = width;
  context.stroke();
}

/** Evens out each cell with its neighbors. */
export function soften(values: Float32Array, columns: number): Float32Array {
  const near = [-columns - 1, -columns, -columns + 1, -1, 0, 1, columns - 1, columns, columns + 1];
  return values.map((value, i) => near.reduce((sum, offset) => sum + (values[i + offset] ?? value), 0) / near.length);
}

function cover({ width, height }: MapModel, areas: Area[]): Float32Array {
  const canvas = document.createElement("canvas");
  canvas.width = Math.ceil(width / CELL);
  canvas.height = Math.ceil(height / CELL);
  const context = canvas.getContext("2d", { willReadFrequently: true });
  if (!context) return new Float32Array(canvas.width * canvas.height);
  context.scale(1 / CELL, 1 / CELL);
  context.lineJoin = context.lineCap = "round";
  for (const area of areas) trace(context, area);
  const { data } = context.getImageData(0, 0, canvas.width, canvas.height);
  return Float32Array.from({ length: data.length / 4 }, (_, i) => data[i * 4 + 3]! / 255);
}

const circle = ({ x, y }: Vector2, radius: number) =>
  Array.from({ length: 12 }, (_, i) => new Vector2(x + Math.cos((i * Math.PI) / 6) * radius, y + Math.sin((i * Math.PI) / 6) * radius));

/** How far each cell is from the edge of what's covered, in cells. */
function depthOf(covered: Float32Array, columns: number): Float32Array {
  const depth = Float32Array.from(covered, (share) => (share > 0.5 ? 1e3 : 0));
  const relax = (i: number, steps: [offset: number, length: number][]) => {
    for (const [offset, length] of steps) depth[i] = Math.min(depth[i]!, (depth[i + offset] ?? 1e3) + length);
  };
  const back: [number, number][] = [[-1, 1], [-columns, 1], [-columns - 1, Math.SQRT2], [-columns + 1, Math.SQRT2]];
  for (let i = 0; i < depth.length; i++) relax(i, back);
  for (let i = depth.length - 1; i >= 0; i--) relax(i, back.map(([offset, length]) => [-offset, length]));
  return depth;
}

export function surveyTerrain(model: MapModel): Terrain {
  const columns = Math.ceil(model.width / CELL);
  const rows = Math.ceil(model.height / CELL);
  const block = cover(model, model.blocks.filter(({ height }) => height > 6).map(({ outline }) => ({ points: outline })));
  const tree = cover(model, [...model.pines, ...model.trees].map(({ at, radius }) => ({ points: circle(at, radius) })));
  const water = cover(model, model.water);
  const depth = depthOf(cover(model, model.paths), columns);
  const widest = depth.reduce((a, b) => Math.max(a, b), 1);
  const cost = Float32Array.from(depth, (inside, i) => {
    if (block[i]! > 0.05) return COST.block;
    if (inside > 0) return COST.path + (COST.pathEdge - COST.path) * (1 - Math.min(1, inside / Math.min(3, widest)));
    if (water[i]! > 0.5) return COST.water;
    return tree[i]! > 0.3 ? COST.tree : COST.open;
  });
  return { columns, rows, model, block, tree, water, cost, routes: new Map() };
}

const cellAt = ({ columns, rows }: Terrain, { x, y }: Vector2) =>
  Math.min(rows - 1, Math.max(0, Math.floor(y / CELL))) * columns + Math.min(columns - 1, Math.max(0, Math.floor(x / CELL)));

/**
 * How well a basestation here hears each cell: less behind buildings and trees. Nobody stands in water, unless the
 * basestation is there too: then it's a raft, or something that only looks like water.
 */
export function hearing(terrain: Terrain, from: Vector2): Float32Array {
  const { columns, rows, block, tree, water } = terrain;
  const heard = new Float32Array(columns * rows);
  const start = cellAt(terrain, from);
  const isAfloat = water[start]! > 0.5;
  for (let i = 0; i < heard.length; i++) {
    const to = new Vector2(((i % columns) + 0.5) * CELL, (Math.floor(i / columns) + 0.5) * CELL);
    const distance = to.distanceTo(from);
    if (distance > REACH) continue;
    const steps = Math.ceil(distance / CELL);
    let lost = 0;
    // A basestation on or in a building isn't in its own way.
    let isHome = block[start]! > 0.5;
    for (let step = 0; step < steps; step++) {
      const share = step / steps;
      const column = Math.floor((from.x + (to.x - from.x) * share) / CELL);
      const at = Math.min(rows - 1, Math.floor((from.y + (to.y - from.y) * share) / CELL)) * columns + Math.min(columns - 1, column);
      if (isHome && block[at]! > 0.5) continue;
      isHome = false;
      lost += (block[at]! * LOST_IN_BLOCK + tree[at]! * LOST_IN_TREE) * CELL;
    }
    heard[i] = Math.exp(-(distance ** 2) / (2 * SPREAD ** 2) - lost) * (isAfloat ? 1 : 1 - water[i]!);
  }
  return heard;
}

/** The cheapest way over the grid, as cells. */
function search({ columns, rows, cost }: Terrain, start: number, end: number): number[] {
  const spent = new Float32Array(cost.length).fill(Infinity);
  const previous = new Int32Array(cost.length).fill(-1);
  const heap: [total: number, cell: number][] = [];
  const ahead = (cell: number) =>
    Math.hypot((cell % columns) - (end % columns), Math.floor(cell / columns) - Math.floor(end / columns)) * COST.path * USED;
  const push = (entry: [number, number]) => {
    let i = heap.push(entry) - 1;
    while (i > 0 && heap[(i - 1) >> 1]![0] > entry[0]) {
      heap[i] = heap[(i - 1) >> 1]!;
      i = (i - 1) >> 1;
    }
    heap[i] = entry;
  };
  const pop = () => {
    const top = heap[0]!;
    const last = heap.pop()!;
    if (heap.length === 0) return top;
    let i = 0;
    for (let child = 1; child < heap.length; child = i * 2 + 1) {
      if (child + 1 < heap.length && heap[child + 1]![0] < heap[child]![0]) child++;
      if (heap[child]![0] >= last[0]) break;
      heap[i] = heap[child]!;
      i = child;
    }
    heap[i] = last;
    return top;
  };

  spent[start] = 0;
  push([ahead(start), start]);
  while (heap.length > 0) {
    const [total, cell] = pop();
    if (cell === end) break;
    if (total > spent[cell]! + ahead(cell) + 1e-3) continue;
    const [x, y] = [cell % columns, Math.floor(cell / columns)];
    for (let dy = -1; dy <= 1; dy++) {
      for (let dx = -1; dx <= 1; dx++) {
        if ((dx === 0 && dy === 0) || x + dx < 0 || x + dx >= columns || y + dy < 0 || y + dy >= rows) continue;
        const next = cell + dy * columns + dx;
        const sum = spent[cell]! + ((cost[cell]! + cost[next]!) / 2) * Math.hypot(dx, dy);
        if (sum >= spent[next]!) continue;
        spent[next] = sum;
        previous[next] = cell;
        push([sum + ahead(next), next]);
      }
    }
  }
  const cells = [];
  for (let cell = end; cell !== -1; cell = previous[cell]!) cells.push(cell);
  return cells.reverse();
}

/** Points at this distance from each other along the same line. */
function respace(line: Vector2[], step: number): Vector2[] {
  const spaced = [line[0]!];
  let left = step;
  for (let i = 1; i < line.length; i++) {
    const [from, to] = [line[i - 1]!, line[i]!];
    const length = from.distanceTo(to);
    for (; left <= length; left += step) spaced.push(from.clone().lerp(to, left / length));
    left -= length;
  }
  return [...spaced, line.at(-1)!];
}

/** Takes the corners off a line that came from a grid. */
function smooth(line: Vector2[]): Vector2[] {
  let points = respace(simplify(line, CELL * 0.75), CELL);
  for (let round = 0; round < 6; round++) {
    points = points.map((point, i) => {
      const [before, after] = [points[i - 1], points[i + 1]];
      return before && after ? point.clone().multiplyScalar(2).add(before).add(after).divideScalar(4) : point;
    });
  }
  return points;
}

/** How someone would walk from one place to another, along the paths where there are any. The way back is the same. */
export function walk(terrain: Terrain, from: Vector2, to: Vector2): Vector2[] {
  const [start, end] = [cellAt(terrain, from), cellAt(terrain, to)];
  if (start > end) return [...walk(terrain, to, from)].reverse();
  const key = `${start}-${end}`;
  const known = terrain.routes.get(key);
  if (known) return known;
  const cells = search(terrain, start, end);
  for (const cell of cells) terrain.cost[cell] = Math.max(COST.path * USED, terrain.cost[cell]! * USED);
  const middle = cells.slice(1, -1).map((cell) => new Vector2(((cell % terrain.columns) + 0.5) * CELL, (Math.floor(cell / terrain.columns) + 0.5) * CELL));
  const line = smooth([from, ...middle, to]);
  terrain.routes.set(key, line);
  return line;
}
