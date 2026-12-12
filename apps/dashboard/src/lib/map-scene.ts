import {
  BoxGeometry,
  BufferGeometry,
  CanvasTexture,
  Color,
  ConeGeometry,
  CylinderGeometry,
  DataTexture,
  DataUtils,
  DirectionalLight,
  Float32BufferAttribute,
  Group,
  HalfFloatType,
  HemisphereLight,
  IcosahedronGeometry,
  InstancedMesh,
  LinearFilter,
  Matrix4,
  Mesh,
  MeshBasicMaterial,
  MeshStandardMaterial,
  PCFShadowMap,
  PerspectiveCamera,
  PlaneGeometry,
  Quaternion,
  RedFormat,
  RingGeometry,
  Scene,
  ShapeUtils,
  SphereGeometry,
  SRGBColorSpace,
  Vector2,
  Vector3,
  WebGLRenderer,
} from "three";
import { OrbitControls } from "three/addons/controls/OrbitControls.js";
import { mergeGeometries } from "three/addons/utils/BufferGeometryUtils.js";
import type { Point } from "@/lib/festival-map";
import { locate, type MapModel, simplify, type Upright } from "@/lib/map-model";
import { hearing, soften, surveyTerrain, trace, walk } from "@/lib/map-terrain";
import { wantsCalm } from "@/lib/motion";

export interface Pin extends Point {
  id: number;
}

/** How many people went from one pin to another, by their ids. */
export interface Trips {
  from: number;
  to: number;
  trips: number;
}

/** What's on the ground. Plain data, so that it's easy to tell when it changed. */
export type Layer = { show: "heat"; heats: [id: number, heat: number][] } | { show: "flow"; trips: Trips[] };

/** Where a place is on the screen, from the top left of the map. */
export interface PinSpot {
  /** Where its pin ends, with its name above. */
  x: number;
  y: number;
  /** From 0, close by, to 1. */
  depth: number;
  /** Where its pin stands on the ground. */
  foot: { x: number; y: number };
}

export interface FestivalScene {
  show(pins: readonly Pin[], layer: Layer): void;
  /** Sends a dot from one pin to another. */
  walk(from: number, to: number): void;
  zoom(factor: number): void;
  look(from: "above" | "side"): void;
  dispose(): void;
}

/** The same orange and blue whatever the event's colors. */
const HEAT = new Color("#e0833c");
const FLOW = new Color("#96a1dd");

const PIN_HEIGHT = 88;
const WATER_DEPTH = 6;
const SLAB = 30;
/** Below 1 lifts the quiet places, so one packed stage doesn't black out the rest. */
const GAMMA = 0.8;
const GLIDE_MS = 900;
const RISE_MS = 1400;
const FADE_MS = 350;
const MAX_DOTS = 320;
const MAX_WALKERS = 40;
/** In world units per second. */
const DOT_SPEED = 42;
const LANE = 3;
/** At least, so that one route alone doesn't turn into a solid line. */
const POINTS_PER_DOT = 5;
const FIELD_OF_VIEW = 20;
/** From straight above, in radians. */
const TILT = { above: 0.001, side: 0.68 };

/** Light enough to stand out on the ground. */
function lift(color: Color): Color {
  const { h, s, l } = color.getHSL({ h: 0, s: 0, l: 0 }, SRGBColorSpace);
  return new Color().setHSL(h, s, 0.22 + l * 0.68, SRGBColorSpace);
}

const easeOut = (t: number) => 1 - (1 - t) ** 3;
const clamp = (value: number, low: number, high: number) => Math.min(high, Math.max(low, value));

async function loadImage(src: string): Promise<HTMLImageElement> {
  const image = new Image();
  image.src = src;
  await image.decode();
  return image;
}

function canvasOf({ width, height }: MapModel, longest: number) {
  const scale = longest / Math.max(width, height);
  const canvas = document.createElement("canvas");
  canvas.width = Math.round(width * scale);
  canvas.height = Math.round(height * scale);
  const context = canvas.getContext("2d")!;
  return { canvas, context, scale };
}

function textureOf(canvas: HTMLCanvasElement) {
  const texture = new CanvasTexture(canvas);
  texture.flipY = false;
  texture.anisotropy = 8;
  return texture;
}

async function drawingTexture(model: MapModel, src: string) {
  const { canvas, context } = canvasOf(model, 4096);
  context.fillStyle = "#4a5160";
  context.fillRect(0, 0, canvas.width, canvas.height);
  if (src) context.drawImage(await loadImage(src), 0, 0, canvas.width, canvas.height);
  const texture = textureOf(canvas);
  texture.colorSpace = SRGBColorSpace;
  return texture;
}

/** How light a drawing is on average, so that a white city map and a night map both end up as dark as the dashboard. */
function lightnessOf(canvas: HTMLCanvasElement): number {
  const small = document.createElement("canvas");
  small.width = small.height = 16;
  const context = small.getContext("2d")!;
  context.drawImage(canvas, 0, 0, 16, 16);
  const { data } = context.getImageData(0, 0, 16, 16);
  let sum = 0;
  for (let i = 0; i < data.length; i += 4) {
    const { r, g, b } = new Color().setRGB(data[i]! / 255, data[i + 1]! / 255, data[i + 2]! / 255, SRGBColorSpace);
    sum += r * 0.2126 + g * 0.7152 + b * 0.0722;
  }
  return sum / 256;
}

/** Triangles with a color or a spot on the drawing each, for everything that doesn't come as a ready-made shape. */
function triangles() {
  const [positions, colors, spots]: [number[], number[], number[]] = [[], [], []];
  return {
    add(corners: Vector3[], color = new Color(1, 1, 1)) {
      for (const { x, y, z } of corners) {
        positions.push(x, y, z);
        colors.push(color.r, color.g, color.b);
        spots.push(x, z);
      }
    },
    build({ width, height }: MapModel): BufferGeometry {
      const geometry = new BufferGeometry();
      geometry.setAttribute("position", new Float32BufferAttribute(positions, 3));
      geometry.setAttribute("color", new Float32BufferAttribute(colors, 3));
      geometry.setAttribute("uv", new Float32BufferAttribute(spots.map((spot, i) => spot / (i % 2 === 0 ? width : height)), 2));
      geometry.computeVertexNormals();
      return geometry;
    },
  };
}

function buildBlocks(model: MapModel) {
  const [roofs, walls] = [triangles(), triangles()];
  const at = ({ x, y }: Vector2, height: number) => new Vector3(x, height, y);
  for (const { shape, outline, height, pitched, color: drawn } of model.blocks) {
    const color = lift(drawn);
    const eaves = pitched ? height * 0.75 : height;
    const { shape: outer, holes } = shape.extractPoints(1);
    const rings = [outer, ...holes].map((ring, i) => (ShapeUtils.isClockWise(ring) === (i === 0) ? [...ring].reverse() : ring));
    for (const ring of rings) {
      ring.forEach((from, i) => {
        const to = ring[(i + 1) % ring.length]!;
        walls.add([at(from, 0), at(from, eaves), at(to, 0), at(to, 0), at(from, eaves), at(to, eaves)], color);
      });
    }
    if (pitched) {
      const center = outline.reduce((sum, p) => sum.add(p), new Vector2()).divideScalar(outline.length);
      const corners = simplify([...outline, outline[0]!], height * 0.4);
      corners.slice(1).forEach((to, i) => {
        const triangle = [at(corners[i]!, eaves), at(center, height * 1.7), at(to, eaves)];
        roofs.add(ShapeUtils.area(outline) > 0 ? triangle : triangle.reverse());
      });
      continue;
    }
    const points = [outer, ...holes].flat();
    for (const face of ShapeUtils.triangulateShape(outer, holes)) {
      const corners = face.map((i) => points[i]!);
      const isUp = ShapeUtils.area(corners) < 0;
      roofs.add((isUp ? corners : corners.reverse()).map((corner) => at(corner, height)));
    }
  }
  return { roofs: roofs.build(model), walls: walls.build(model) };
}

function buildGates(model: MapModel): BufferGeometry[] {
  return model.gates.flatMap(({ points, width, height, color }) =>
    points.slice(1).map((to, i) => {
      const from = points[i]!;
      // The first and last stretch stand on the ground, what's between them goes over the path.
      const isBeam = i > 0 && i < points.length - 2;
      const tall = isBeam ? height * 0.25 : height;
      const box = new BoxGeometry(from.distanceTo(to) + width, tall, width);
      box.rotateY(-Math.atan2(to.y - from.y, to.x - from.x));
      box.translate((from.x + to.x) / 2, height - tall / 2, (from.y + to.y) / 2);
      const tint = new Float32Array(box.getAttribute("position").count * 3);
      for (let v = 0; v < tint.length; v += 3) lift(color).toArray(tint, v);
      box.setAttribute("color", new Float32BufferAttribute(tint, 3));
      return box;
    }),
  );
}

/** Stands a copy of `shape`, which is 1 wide and high, on each spot. */
function plant(shape: BufferGeometry, material: MeshStandardMaterial, uprights: Upright[], isWild: boolean): InstancedMesh {
  const mesh = new InstancedMesh(shape, material, uprights.length);
  const turn = new Quaternion();
  uprights.forEach(({ at, radius, height, color }, i) => {
    // No two are the same.
    const vary = 0.86 + ((i * 0.618) % 1) * 0.28;
    if (isWild) turn.setFromAxisAngle(new Vector3(0, 1, 0), i * 2.4);
    const size = new Vector3(radius, height * vary, radius);
    mesh.setMatrixAt(i, new Matrix4().compose(new Vector3(at.x, 0, at.y), turn, size));
    mesh.setColorAt(i, lift(color));
  });
  mesh.castShadow = mesh.receiveShadow = true;
  return mesh;
}

const pineShape = () =>
  mergeGeometries([
    new ConeGeometry(1, 0.62, 7).translate(0, 0.43, 0),
    new ConeGeometry(0.72, 0.5, 7).translate(0, 0.75, 0),
    new CylinderGeometry(0.14, 0.16, 0.16, 5).translate(0, 0.08, 0),
  ]);

const treeShape = () =>
  mergeGeometries([
    new IcosahedronGeometry(1, 2).scale(1, 0.38, 1).translate(0, 0.62, 0),
    new CylinderGeometry(0.16, 0.2, 0.4, 5).toNonIndexed().translate(0, 0.2, 0),
  ]);

const tentShape = () => new ConeGeometry(1.15, 1, 4).rotateY(Math.PI / 4).translate(0, 0.5, 0);

/** Where on the ground something is, and what the heat and the flow are there. */
const SHARED_GLSL = /* glsl */ `
  varying vec3 vPlace;
  varying vec3 vFacing;
  uniform vec2 uSize;
  uniform sampler2D uHeat;
  uniform sampler2D uFlow;
  uniform sampler2D uWater;
  uniform float uHeatOn;
  uniform float uFlowOn;
  uniform vec3 uHeatColor;
  uniform vec3 uFlowColor;
  uniform float uLight;
  uniform float uTint;
  vec3 mute(vec3 color) {
    return mix(vec3(dot(color, vec3(0.2126, 0.7152, 0.0722))), color, uTint) * uLight;
  }
`;

const GROUND_GLSL = /* glsl */ `
  vec2 spot = vPlace.xz / uSize;
  float wet = texture2D(uWater, spot).r;
  diffuseColor.rgb = mix(mute(diffuseColor.rgb), vec3(0.016, 0.034, 0.062), wet * 0.75);
  float heat = texture2D(uHeat, spot).r * uHeatOn;
  float flow = texture2D(uFlow, spot).r * uFlowOn;
  float halo = texture2D(uFlow, spot, 5.0).r * uFlowOn;
  float ring = heat * 7.0;
  float line = 1.0 - smoothstep(0.0, 1.4, abs(fract(ring - 0.5) - 0.5) / max(fwidth(ring), 1e-4));
  diffuseColor.rgb *= (1.0 - heat * 0.8) * (1.0 - flow);
  vec3 glow = mix(uHeatColor, vec3(1.0, 0.62, 0.3), smoothstep(0.7, 1.0, heat) * 0.6) * (heat * 0.82 + line * 0.1 * smoothstep(0.04, 0.2, heat))
    + mix(uFlowColor, vec3(0.8, 0.84, 1.0), flow * flow * 0.2) * (flow * 0.8 + halo * 0.22);
`;

/** Things that stand in the heat light up on the side it comes from, the most at their feet. */
const OBJECT_GLSL = /* glsl */ `
  diffuseColor.rgb = mute(diffuseColor.rgb);
  vec2 spot = (vPlace.xz + vFacing.xz * 9.0) / uSize;
  float fade = exp(-vPlace.y / 26.0);
  vec3 glow = uHeatColor * texture2D(uHeat, spot).r * uHeatOn * (0.1 + 0.6 * fade)
    + uFlowColor * texture2D(uFlow, spot, 3.0).r * uFlowOn * 0.35 * fade;
`;

export async function createFestivalScene(
  host: HTMLElement,
  model: MapModel,
  onPlace: (id: number, spot: PinSpot) => void,
): Promise<FestivalScene> {
  const { width, height } = model;
  const terrain = surveyTerrain(model);
  const [ground, drawing] = await Promise.all([drawingTexture(model, model.ground), drawingTexture(model, model.drawing)]);

  const renderer = new WebGLRenderer({ antialias: true, alpha: true });
  renderer.setPixelRatio(Math.min(2, devicePixelRatio));
  renderer.shadowMap.enabled = true;
  renderer.shadowMap.type = PCFShadowMap;
  renderer.domElement.className = "absolute inset-0 size-full cursor-grab active:cursor-grabbing";
  host.prepend(renderer.domElement);

  const scene = new Scene();
  const camera = new PerspectiveCamera(FIELD_OF_VIEW, 1, 50, 12000);

  const field = new DataTexture(new Uint16Array(terrain.columns * terrain.rows), terrain.columns, terrain.rows, RedFormat, HalfFloatType);
  field.minFilter = field.magFilter = LinearFilter;
  const flow = canvasOf(model, 3072);
  flow.context.lineCap = flow.context.lineJoin = "round";
  const flowTexture = textureOf(flow.canvas);
  const water = canvasOf(model, 2048);
  water.context.scale(water.scale, water.scale);
  water.context.fillStyle = water.context.strokeStyle = "#fff";
  water.context.lineCap = water.context.lineJoin = "round";
  for (const area of model.water) trace(water.context, area);
  // A bridge or a pier is drawn over the water.
  water.context.globalCompositeOperation = "destination-out";
  for (const area of model.paths) trace(water.context, area);

  const shared = {
    uSize: { value: new Vector2(width, height) },
    uHeat: { value: field },
    uFlow: { value: flowTexture },
    uWater: { value: textureOf(water.canvas) },
    uHeatOn: { value: 0 },
    uFlowOn: { value: 0 },
    uHeatColor: { value: HEAT },
    uFlowColor: { value: FLOW },
  };
  const lightness = lightnessOf(ground.image as HTMLCanvasElement);
  const groundLight = clamp(0.05 / lightness, 0.05, 2.2);

  function material(glsl: string, light: number, tint: number, options: ConstructorParameters<typeof MeshStandardMaterial>[0]) {
    const made = new MeshStandardMaterial({ roughness: 0.95, metalness: 0, ...options });
    made.onBeforeCompile = (shader) => {
      Object.assign(shader.uniforms, shared, { uLight: { value: light }, uTint: { value: tint } });
      shader.vertexShader = shader.vertexShader
        .replace("#include <common>", "#include <common>\nvarying vec3 vPlace;\nvarying vec3 vFacing;")
        .replace(
          "#include <project_vertex>",
          /* glsl */ `#include <project_vertex>
          mat4 toWorld = modelMatrix;
          #ifdef USE_INSTANCING
            toWorld = modelMatrix * instanceMatrix;
          #endif
          vPlace = (toWorld * vec4(transformed, 1.0)).xyz;
          vFacing = normalize(mat3(toWorld) * objectNormal);`,
        );
      shader.fragmentShader = shader.fragmentShader
        .replace("#include <common>", `#include <common>\n${SHARED_GLSL}`)
        .replace("#include <color_fragment>", `#include <color_fragment>\n${glsl}`)
        .replace("#include <emissivemap_fragment>", "#include <emissivemap_fragment>\ntotalEmissiveRadiance += glow;");
    };
    made.customProgramCacheKey = () => glsl;
    return made;
  }

  const plane = new PlaneGeometry(width, height, terrain.columns - 1, terrain.rows - 1).rotateX(-Math.PI / 2).translate(width / 2, 0, height / 2);
  const surface = plane.getAttribute("position");
  const depth = soften(soften(terrain.water, terrain.columns), terrain.columns);
  for (let i = 0; i < surface.count; i++) surface.setY(i, -WATER_DEPTH * depth[i]!);
  plane.computeVertexNormals();
  const spots = plane.getAttribute("uv");
  for (let i = 0; i < spots.count; i++) spots.setXY(i, surface.getX(i) / width, surface.getZ(i) / height);
  const floor = new Mesh(plane, material(GROUND_GLSL, groundLight, 0.6, { map: ground }));
  floor.receiveShadow = true;
  scene.add(floor);

  const edge = triangles();
  const [columns, rows] = [terrain.columns, terrain.rows];
  const rim = [
    ...Array.from({ length: columns }, (_, x) => x),
    ...Array.from({ length: rows }, (_, y) => y * columns + columns - 1),
    ...Array.from({ length: columns }, (_, x) => rows * columns - 1 - x),
    ...Array.from({ length: rows }, (_, y) => (rows - 1 - y) * columns),
  ].map((i) => new Vector3().fromBufferAttribute(surface, i));
  rim.forEach((from, i) => {
    const to = rim[(i + 1) % rim.length]!;
    const [fromBelow, toBelow] = [from, to].map(({ x, z }) => new Vector3(x, -SLAB, z)) as [Vector3, Vector3];
    edge.add([from, to, fromBelow, to, toBelow, fromBelow]);
  });
  scene.add(new Mesh(edge.build(model), new MeshBasicMaterial({ color: "#20243a" })));

  const objects = new Group();
  const objectLight = clamp(groundLight * 2.2, 0.45, 0.9);
  const solid = material(OBJECT_GLSL, objectLight, 0.85, { vertexColors: true });
  const planted = material(OBJECT_GLSL, objectLight, 0.85, { flatShading: true });
  const { roofs, walls } = buildBlocks(model);
  const meshes = [
    new Mesh(roofs, material(OBJECT_GLSL, objectLight, 0.85, { map: drawing })),
    new Mesh(walls, solid),
    ...buildGates(model).map((gate) => new Mesh(gate, solid)),
    ...(model.pines.length > 0 ? [plant(pineShape(), planted, model.pines, true)] : []),
    ...(model.trees.length > 0 ? [plant(treeShape(), planted, model.trees, true)] : []),
    ...(model.tents.length > 0 ? [plant(tentShape(), planted, model.tents, false)] : []),
  ];
  for (const mesh of meshes) mesh.castShadow = mesh.receiveShadow = true;
  objects.add(...meshes);
  objects.scale.y = 0.001;
  scene.add(objects);

  scene.add(new HemisphereLight("#cdd6ff", "#1a1d2b", 1.5));
  const sun = new DirectionalLight("#fff1de", 2.6);
  sun.position.set(width / 2 - 620, 900, height / 2 - 420);
  sun.target.position.set(width / 2, 0, height / 2);
  const half = Math.hypot(width, height) / 2;
  Object.assign(sun.shadow.camera, { left: -half, right: half, top: half, bottom: -half, near: 100, far: 2600 });
  sun.shadow.camera.updateProjectionMatrix();
  sun.shadow.mapSize.set(4096, 4096);
  sun.shadow.normalBias = 1.2;
  sun.shadow.radius = 3;
  sun.castShadow = true;
  scene.add(sun, sun.target);

  const stems = new Group();
  scene.add(stems);
  const stemMaterial = new MeshBasicMaterial({ color: "#f0f1f7", transparent: true, opacity: 0.55 });
  const stemShape = new CylinderGeometry(0.7, 0.7, PIN_HEIGHT, 6).translate(0, PIN_HEIGHT / 2, 0);
  const footShape = new RingGeometry(4.5, 6.5, 32).rotateX(-Math.PI / 2).translate(0, 0.8, 0);

  const dots = new InstancedMesh(new SphereGeometry(1, 10, 8), new MeshBasicMaterial({ color: "#f6f7ff" }), MAX_DOTS + MAX_WALKERS);
  dots.frustumCulled = false;
  dots.count = 0;
  scene.add(dots);

  const controls = new OrbitControls(camera, renderer.domElement);
  controls.enableDamping = true;
  controls.rotateSpeed = 0.45;
  controls.dampingFactor = 0.08;
  controls.maxPolarAngle = 1.36;
  controls.zoomToCursor = true;
  controls.screenSpacePanning = false;

  const isCalm = wantsCalm();
  const began = performance.now();
  let drawn = began;
  let isDirty = true;
  let pins: readonly Pin[] = [];
  let layer: Layer = { show: "heat", heats: [] };
  let heard = new Map<number, Float32Array>();
  let glide = { from: new Map<number, number>(), to: new Map<number, number>(), began: 0, isDone: true };
  /** Not painted yet. */
  let nextTrips: readonly Trips[] | undefined;
  let streams: { line: Vector2[]; dots: number }[] = [];
  let walkers: { line: Vector2[]; began: number; ms: number }[] = [];
  let flight: { from: { position: Vector3; target: Vector3 }; to: { position: Vector3; target: Vector3 }; began: number; ms: number } | undefined;

  /** Where the camera has to be to see the whole map from this angle. */
  function viewFrom(tilt: number) {
    const direction = new Vector3(0, Math.cos(tilt), Math.sin(tilt));
    const target = new Vector3(width / 2, 0, height / 2);
    const probe = camera.clone();
    let distance = 2000;
    const corners = [0, width].flatMap((x) => [0, height].flatMap((z) => [-SLAB, PIN_HEIGHT].map((y) => new Vector3(x, y, z))));
    for (let round = 0; round < 12; round++) {
      probe.position.copy(target).addScaledVector(direction, distance);
      probe.lookAt(target);
      probe.updateMatrixWorld();
      const seen = corners.map((corner) => corner.clone().project(probe));
      const [low, high] = [Math.min(...seen.map(({ y }) => y)), Math.max(...seen.map(({ y }) => y))];
      const wide = Math.max(...seen.map(({ x }) => Math.abs(x)));
      distance *= Math.max(wide, (high - low) / 2) / 0.985;
      const perUnit = 1 / (distance * Math.tan((FIELD_OF_VIEW * Math.PI) / 360));
      target.z -= (low + high) / 2 / perUnit / Math.max(0.3, Math.cos(tilt));
    }
    return { position: target.clone().addScaledVector(direction, distance), target, distance };
  }

  function fly(tilt: number, ms: number) {
    const to = viewFrom(tilt);
    controls.minDistance = to.distance * 0.18;
    controls.maxDistance = to.distance * 1.15;
    flight = { from: { position: camera.position.clone(), target: controls.target.clone() }, to, began: performance.now(), ms: isCalm ? 0 : ms };
  }

  let tilt: keyof typeof TILT = "side";
  const observer = new ResizeObserver(() => {
    const { clientWidth, clientHeight } = host;
    if (clientWidth === 0 || clientHeight === 0) return;
    const isFirst = camera.position.lengthSq() === 0;
    renderer.setSize(clientWidth, clientHeight, false);
    camera.aspect = clientWidth / clientHeight;
    camera.updateProjectionMatrix();
    if (isFirst) {
      const start = viewFrom(TILT.above);
      camera.position.copy(start.position);
      controls.target.copy(start.target);
      fly(TILT[tilt], RISE_MS);
    } else {
      fly(TILT[tilt], 0);
    }
    isDirty = true;
  });
  observer.observe(host);

  function paintHeat(heats: ReadonlyMap<number, number>) {
    const total = new Float32Array(terrain.columns * terrain.rows);
    for (const [id, heat] of heats) heard.get(id)?.forEach((share, i) => (total[i]! += share * heat));
    const peak = total.reduce((a, b) => Math.max(a, b), 0) || 1;
    const data = field.image.data as Uint16Array;
    total.forEach((heat, i) => (data[i] = DataUtils.toHalfFloat((heat / peak) ** GAMMA)));
    field.needsUpdate = true;
  }

  function lineBetween(from: number, to: number): Vector2[] | undefined {
    const [start, end] = [from, to].map((id) => pins.find((pin) => pin.id === id));
    return start && end && walk(terrain, locate(model, start), locate(model, end));
  }

  /** Lines as wide as the number of people who took that stretch, whichever way and wherever they were going. */
  function paintFlow(trips: readonly Trips[]) {
    const routes = trips.flatMap(({ from, to, trips }) => {
      const line = lineBetween(from, to);
      return line ? [{ line, trips }] : [];
    });
    const load = new Float32Array(terrain.columns * terrain.rows);
    const cellOf = ({ x, y }: Vector2) =>
      clamp(Math.floor((y / height) * terrain.rows), 0, terrain.rows - 1) * terrain.columns + clamp(Math.floor((x / width) * terrain.columns), 0, terrain.columns - 1);
    for (const { line, trips } of routes) {
      const near = new Set<number>();
      for (const point of line) {
        for (const dy of [-1, 0, 1]) for (const dx of [-1, 0, 1]) near.add(cellOf(point) + dy * terrain.columns + dx);
      }
      for (const cell of near) if (cell >= 0 && cell < load.length) load[cell]! += trips;
    }
    const { canvas, context, scale } = flow;
    context.setTransform(1, 0, 0, 1, 0, 0);
    context.globalCompositeOperation = "source-over";
    context.fillStyle = "#000";
    context.fillRect(0, 0, canvas.width, canvas.height);
    context.globalCompositeOperation = "lighten";
    context.scale(scale, scale);
    const most = load.reduce((a, b) => Math.max(a, b), 1);
    for (const { line } of routes) {
      for (let i = 1; i < line.length; i++) {
        const [from, to] = [line[i - 1]!, line[i]!];
        const share = load[cellOf(to)]! / most;
        const gray = Math.round(70 + 185 * share ** 0.6);
        context.strokeStyle = `rgb(${gray} ${gray} ${gray})`;
        context.lineWidth = 2 + 13 * share ** 0.8;
        context.beginPath();
        context.moveTo(from.x, from.y);
        context.lineTo(to.x, to.y);
        context.stroke();
      }
    }
    flowTexture.needsUpdate = true;
    const walked = routes.reduce((sum, { trips, line }) => sum + trips * line.length, 0) || 1;
    streams = routes.map(({ line, trips }) => ({
      line,
      dots: Math.round(Math.min((MAX_DOTS * trips * line.length) / walked, line.length / POINTS_PER_DOT)),
    }));
  }

  const [spot, size, upright] = [new Vector3(), new Vector3(), new Quaternion()];
  const placed = new Matrix4();
  /** Puts a dot this far along a line, on the right of it, so that people who go the other way don't walk through it. */
  function putDot(line: Vector2[], share: number, radius: number) {
    const along = clamp(share, 0, 0.9999) * (line.length - 1);
    const [from, to] = [line[Math.floor(along)]!, line[Math.floor(along) + 1]!];
    const ahead = to.clone().sub(from).normalize();
    const at = from.clone().lerp(to, along % 1).add(new Vector2(-ahead.y, ahead.x).multiplyScalar(LANE));
    const grow = Math.min(1, share * 12, (1 - share) * 12);
    dots.setMatrixAt(dots.count++, placed.compose(spot.set(at.x, radius + 1, at.y), upright, size.setScalar(radius * grow)));
  }

  function moveDots(now: number) {
    dots.count = 0;
    walkers = walkers.filter(({ began, ms }) => now - began < ms);
    for (const { line, began, ms } of walkers) putDot(line, (now - began) / ms, 4);
    if (layer.show === "flow" && !isCalm) {
      for (const { line, dots: count } of streams) {
        const ms = ((line.length * 5) / DOT_SPEED) * 1000;
        for (let i = 0; i < count && dots.count < MAX_DOTS + MAX_WALKERS; i++) putDot(line, (now / ms + i / count) % 1, 2.3);
      }
    }
    dots.instanceMatrix.needsUpdate = true;
  }

  function placePins() {
    for (const pin of pins) {
      const { x, y } = locate(model, pin);
      const [foot, top] = [0, PIN_HEIGHT].map((up) => {
        spot.set(x, up, y).project(camera);
        return { x: ((spot.x + 1) / 2) * host.clientWidth, y: ((1 - spot.y) / 2) * host.clientHeight, depth: spot.z };
      }) as [PinSpot["foot"], Omit<PinSpot, "foot">];
      onPlace(pin.id, { ...top, foot });
    }
  }

  function draw(now: number) {
    const rise = isCalm ? 1 : clamp((now - began) / RISE_MS, 0, 1);
    const isRising = objects.scale.y !== 1;
    if (isRising) objects.scale.y = rise === 1 ? 1 : Math.max(0.001, easeOut(clamp(rise * 1.6 - 0.6, 0, 1)));
    renderer.shadowMap.autoUpdate = isRising;

    if (flight) {
      const share = flight.ms === 0 ? 1 : clamp((now - flight.began) / flight.ms, 0, 1);
      const eased = share * share * (3 - 2 * share);
      camera.position.lerpVectors(flight.from.position, flight.to.position, eased);
      controls.target.lerpVectors(flight.from.target, flight.to.target, eased);
      if (share === 1) flight = undefined;
      isDirty = true;
    }
    if (controls.update()) isDirty = true;

    if (!glide.isDone) {
      const share = isCalm ? 1 : clamp((now - glide.began) / GLIDE_MS, 0, 1);
      const ids = new Set([...glide.from.keys(), ...glide.to.keys()]);
      paintHeat(new Map([...ids].map((id) => {
        const from = glide.from.get(id) ?? 0;
        return [id, from + ((glide.to.get(id) ?? 0) - from) * easeOut(share)];
      })));
      glide.isDone = share === 1;
      isDirty = true;
    }
    if (nextTrips) {
      paintFlow(nextTrips);
      nextTrips = undefined;
    }
    for (const [uniform, on] of [[shared.uHeatOn, layer.show === "heat"], [shared.uFlowOn, layer.show === "flow"]] as const) {
      const step = isCalm ? 1 : (now - drawn) / FADE_MS;
      const next = clamp(uniform.value + (on ? step : -step), 0, 1);
      if (next !== uniform.value) [uniform.value, isDirty] = [next, true];
    }
    drawn = now;
    const isMoving = walkers.length > 0 || dots.count > 0 || (layer.show === "flow" && !isCalm);
    if (isMoving) moveDots(now);
    if (!isDirty && !isMoving && !isRising) return;
    isDirty = false;
    renderer.render(scene, camera);
    placePins();
  }
  /** Frames that nobody sees pile up, and closing the map has to wait for all of them. */
  const onScreen = new IntersectionObserver((entries) => renderer.setAnimationLoop(entries.at(-1)?.isIntersecting ? draw : null));
  onScreen.observe(host);

  return {
    show(nextPins, nextLayer) {
      const spotsOf = (all: readonly Pin[]) => all.map(({ id, x, y }) => `${id}:${x}:${y}`).join();
      if (spotsOf(nextPins) !== spotsOf(pins)) {
        heard = new Map(nextPins.map((pin) => [pin.id, hearing(terrain, locate(model, pin))]));
        stems.clear();
        for (const pin of nextPins) {
          const { x, y } = locate(model, pin);
          const pole = new Group();
          pole.add(new Mesh(stemShape, stemMaterial), new Mesh(footShape, stemMaterial));
          pole.position.set(x, 0, y);
          stems.add(pole);
        }
      }
      pins = nextPins;
      layer = nextLayer;
      if (layer.show === "heat") glide = { from: new Map(glide.to), to: new Map(layer.heats), began: performance.now(), isDone: false };
      else nextTrips = layer.trips;
      isDirty = true;
    },
    walk(from, to) {
      if (isCalm || document.hidden || layer.show === "flow" || walkers.length >= MAX_WALKERS) return;
      const line = lineBetween(from, to);
      if (line) walkers.push({ line, began: performance.now(), ms: 900 + line.length * 14 });
    },
    zoom(factor) {
      const to = camera.position.clone().sub(controls.target).multiplyScalar(factor).clampLength(controls.minDistance, controls.maxDistance);
      const target = controls.target.clone();
      flight = {
        from: { position: camera.position.clone(), target },
        to: { position: to.add(target), target },
        began: performance.now(),
        ms: isCalm ? 0 : 250,
      };
    },
    look(from) {
      tilt = from;
      fly(TILT[from], 700);
    },
    dispose() {
      observer.disconnect();
      onScreen.disconnect();
      controls.dispose();
      renderer.setAnimationLoop(null);
      scene.traverse((object) => {
        if (object instanceof Mesh) object.geometry.dispose();
      });
      for (const texture of [ground, drawing, field, flowTexture, shared.uWater.value]) texture.dispose();
      renderer.dispose();
      renderer.forceContextLoss();
      renderer.domElement.remove();
    },
  };
}
