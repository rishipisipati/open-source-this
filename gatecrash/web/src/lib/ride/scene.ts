// Ride scene (three.js, lazy-loaded with the Ride route). Flat-shaded procedural low poly:
// sky dome, layered hills, pines, endless 4-lane road from recycled segments, gate arch with option
// panels, speed-limit sign, motorbike + rider, shards. Purely visual: it never decides outcomes.
import {
  AmbientLight,
  BackSide,
  BoxGeometry,
  BufferAttribute,
  BufferGeometry,
  CircleGeometry,
  Color,
  ConeGeometry,
  CylinderGeometry,
  DirectionalLight,
  DynamicDrawUsage,
  Float32BufferAttribute,
  Fog,
  Group,
  HemisphereLight,
  IcosahedronGeometry,
  InstancedMesh,
  Material,
  Matrix4,
  Mesh,
  MeshBasicMaterial,
  MeshLambertMaterial,
  NoToneMapping,
  Object3D,
  PerspectiveCamera,
  PlaneGeometry,
  Quaternion,
  RingGeometry,
  Scene,
  Shape,
  ShapeGeometry,
  SphereGeometry,
  SRGBColorSpace,
  TetrahedronGeometry,
  Texture,
  Vector3,
  WebGLRenderer,
} from 'three';
import { mergeGeometries } from 'three/examples/jsm/utils/BufferGeometryUtils.js';
import { panelTexture, signTexture } from './textures';
import type { Wildlife } from './wildlife';

export const LANE_W = 3.2;
export const laneX = (i: number) => (i - 1.5) * LANE_W;
const ROAD_HALF = LANE_W * 2;
const SEG = 36; // road segment length (4 dash periods of 3 m dash + 6 m gap)
const NSEG = 16;
const BAND = 240; // pine band length
const PANEL_W = 3.1; // spec 3.2 x 2.1; 3.1 leaves a gap between neighbouring lanes (3.2 m apart)
const PANEL_H = 2.03;
const BEAM_Y = 6.7;
const PANEL_Y = BEAM_Y - 0.45 - PANEL_H / 2 - 0.05;
const CAM_BACK = 6.0; // spec 3.8 m; at 0.68 scale 3.8 m filled a third of the screen
const CAM_UP = 2.4;
const LOOK_AHEAD = 22;
const LOOK_Y = -2.4; // puts the bike centre at ~62% of the viewport height
const FOV = 60;
const BIKE_SCALE = 0.68; // v1 0.85 x 0.8
/** Road bend: lateral offset = BEND * curve * d^2 at d metres ahead of the camera (vertex shader). */
const BEND = 0.002;
// VR (WebXR): first person on a full-size bike. The headset pose is relative to the rig, whose origin
// sits at seated eye height just behind the tank ('local' reference space = origin at the head).
const VR_EYE_Y = 1.45;
const VR_EYE_BACK = 0.3;
const VR_PREVIEW_FOV = 80;

export interface Palette {
  [k: string]: string;
}
const SCENE_KEYS = ['sky-top', 'sky-bottom', 'sun', 'hill-1', 'hill-2', 'hill-3', 'pine', 'pine-shade', 'trunk', 'road', 'road-edge', 'verge', 'lane-line', 'gate-frame', 'gate-post', 'fog', 'bike-body', 'bike-dark', 'rider', 'shard-ok', 'shard-fail', 'sign-ring', 'sign-ink', 'face'];

/** Colours from tokens.css (--scene-*, --lane-*), read once at scene init. */
export function readPalette(): Palette {
  const cs = getComputedStyle(document.documentElement);
  const p: Palette = {};
  for (const k of SCENE_KEYS) p[k] = cs.getPropertyValue(`--scene-${k}`).trim() || '#888888';
  for (const l of ['a', 'b', 'c', 'd']) {
    p[`lane-${l}`] = cs.getPropertyValue(`--lane-${l}`).trim() || '#888888';
    p[`lane-${l}-ink`] = cs.getPropertyValue(`--lane-${l}-ink`).trim() || '#ffffff';
  }
  p['success'] = cs.getPropertyValue('--success').trim() || '#1fa971';
  p['ghost'] = cs.getPropertyValue('--ghost-rider').trim() || '#7fd6ff';
  p['ghost-alpha'] = cs.getPropertyValue('--ghost-rider-alpha').trim() || '0.38';
  return p;
}

export function webglAvailable(): boolean {
  try {
    const c = document.createElement('canvas');
    return !!(c.getContext('webgl2') || c.getContext('webgl'));
  } catch {
    return false;
  }
}

/** Seeded PRNG so the scenery is identical every ride (and in screenshots/tests). */
function rng(seed: number) {
  let s = seed >>> 0;
  return () => {
    s = (s + 0x6d2b79f5) >>> 0;
    let t = s;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

function colorize(g: BufferGeometry, hex: string): BufferGeometry {
  const geo = g.index ? g.toNonIndexed() : g;
  const c = new Color(hex);
  const n = geo.getAttribute('position').count;
  const arr = new Float32Array(n * 3);
  for (let i = 0; i < n; i++) arr.set([c.r, c.g, c.b], i * 3);
  geo.setAttribute('color', new BufferAttribute(arr, 3));
  geo.deleteAttribute('uv');
  if (geo !== g) g.dispose();
  return geo;
}
function place(g: BufferGeometry, x: number, y: number, z: number, sx = 1, sy = 1, sz = 1, rx = 0, ry = 0, rz = 0): BufferGeometry {
  const m = new Matrix4().compose(new Vector3(x, y, z), new Quaternion().setFromEuler(new Object3D().rotation.set(rx, ry, rz)), new Vector3(sx, sy, sz));
  g.applyMatrix4(m);
  return g;
}
function quad(x0: number, x1: number, z0: number, z1: number, y: number, hex: string): BufferGeometry {
  const g = new PlaneGeometry(x1 - x0, z1 - z0);
  g.rotateX(-Math.PI / 2);
  g.translate((x0 + x1) / 2, y, (z0 + z1) / 2);
  return colorize(g, hex);
}

interface Shard {
  life: number;
  p: Vector3;
  v: Vector3;
  r: Vector3;
  w: Vector3;
}

interface Gate {
  group: Group;
  z: number;
  panels: Mesh[];
  outlines: Mesh[];
  arrow: Mesh;
  /** geometries, materials and textures owned by this gate */
  disp: { dispose(): void }[];
  hidden: Set<number>;
}

export class RideScene {
  readonly renderer: WebGLRenderer;
  private scene = new Scene();
  private camera = new PerspectiveCamera(FOV, 1, 0.1, 1600);
  private p: Palette;
  private disposables: { dispose(): void }[] = [];
  private segments: Mesh[] = [];
  private bands: Mesh[] = [];
  private follow: Object3D[] = [];
  private tints: Mesh[] = [];
  private bike = new Group();
  private rider = new Group();
  private ring: Mesh;
  private gate: Gate | null = null;
  private sign: { group: Group; tex: Texture; z: number; age: number } | null = null;
  private shards: Shard[] = [];
  private shardMesh: InstancedMesh;
  private shardMat: MeshLambertMaterial;
  private tmp = new Object3D();
  // visual state
  private x = laneX(1);
  private camX = laneX(1);
  private vx = 0;
  private lean = 0;
  private tuck = 0;
  private fov = FOV;
  private wobbleT = -1;
  private shakeT = -1;
  private ringT = -1;
  private flash: { lane: number; t: number } | null = null;
  private correctHi: { lane: number; t: number } | null = null;
  private time = 0;
  private bendU = { value: 0 };
  private camZU = { value: 0 };
  private bendTarget = 0;
  private ghost: { group: Group; mats: MeshBasicMaterial[] } | null = null;
  private ghostX = laneX(0);
  private wasBoosting = false;
  private bikeScale = BIKE_SCALE;
  /** VR rig: parent of the camera (and of the in-world HUD); null outside VR mode. */
  rig: Group | null = null;
  wild: Wildlife | null = null;

  constructor(private canvas: HTMLCanvasElement, palette: Palette) {
    this.p = palette;
    this.renderer = new WebGLRenderer({ canvas, antialias: true, powerPreference: 'high-performance' });
    this.renderer.setPixelRatio(Math.min(window.devicePixelRatio || 1, 2));
    this.renderer.outputColorSpace = SRGBColorSpace;
    this.renderer.toneMapping = NoToneMapping;
    this.scene.fog = new Fog(new Color(palette['fog']), 110, 560);
    this.scene.background = new Color(palette['sky-bottom']);

    const hemi = new HemisphereLight(0xffffff, new Color(palette['verge']), 1.1);
    const sun = new DirectionalLight(0xffffff, 1.5);
    sun.position.set(-6, 10, 6);
    this.scene.add(hemi, sun, new AmbientLight(0xffffff, 0.35));

    this.buildSky();
    this.buildHills();
    this.buildGround();
    this.buildRoad();
    this.buildPines();
    this.buildBike();
    const ringGeo = this.track(new RingGeometry(0.9, 1.1, 24));
    ringGeo.rotateX(-Math.PI / 2);
    this.ring = new Mesh(ringGeo, this.track(new MeshBasicMaterial({ color: new Color(palette['success']), transparent: true, opacity: 0 })));
    this.ring.position.y = 0.06;
    this.scene.add(this.ring);

    this.shardMat = this.bendMat(this.track(new MeshLambertMaterial({ flatShading: true })));
    this.shardMesh = new InstancedMesh(this.track(new TetrahedronGeometry(0.28)), this.shardMat, 48);
    this.shardMesh.instanceMatrix.setUsage(DynamicDrawUsage);
    this.shardMesh.count = 0;
    this.shardMesh.frustumCulled = false;
    this.scene.add(this.shardMesh);
  }

  /**
   * Switch to VR mode: WebXR on the renderer, camera inside a rig that rides the bike, rider hidden,
   * bike at full size. Comfort: no roll, shake or FOV kick reach the camera in this mode.
   * Outside an XR session the same rig camera gives a first-person desktop preview.
   */
  enableXR(): Group {
    if (this.rig) return this.rig;
    this.renderer.xr.enabled = true;
    this.renderer.xr.setReferenceSpaceType('local');
    this.renderer.xr.setFoveation(1);
    const rig = new Group();
    rig.add(this.camera);
    this.camera.position.set(0, 0, 0);
    this.camera.rotation.set(-0.12, 0, 0);
    this.camera.fov = this.fov = VR_PREVIEW_FOV;
    this.camera.near = 0.05;
    this.camera.updateProjectionMatrix();
    this.scene.add(rig);
    this.rig = rig;
    this.rider.visible = false;
    this.bikeScale = 1;
    this.bike.scale.setScalar(1);
    return rig;
  }

  get presenting(): boolean {
    return this.renderer.xr.isPresenting;
  }

  /** Attach scenery wildlife (lazy so the scene stays usable without it). */
  addWildlife(make: (scene: Scene, palette: Palette, bend: <T extends Material>(m: T) => T) => Wildlife) {
    this.wild = make(this.scene, this.p, (m) => this.bendMat(m));
  }

  private track<T extends { dispose(): void }>(d: T): T {
    this.disposables.push(d);
    return d;
  }

  /** Curved-world vertex patch: world x shifts by bend * d^2 with d = distance ahead of the camera. */
  bendMat<T extends Material>(m: T): T {
    const bend = this.bendU;
    const camZ = this.camZU;
    m.onBeforeCompile = (sh) => {
      sh.uniforms['uBend'] = bend;
      sh.uniforms['uCamZ'] = camZ;
      sh.vertexShader = 'uniform float uBend;\nuniform float uCamZ;\n' + sh.vertexShader.replace(
        '#include <project_vertex>',
        `vec4 mvPosition = vec4( transformed, 1.0 );
#ifdef USE_INSTANCING
  mvPosition = instanceMatrix * mvPosition;
#endif
  vec4 bw = modelMatrix * mvPosition;
  float bd = max(0.0, uCamZ - bw.z);
  bw.x += uBend * bd * bd;
  mvPosition = viewMatrix * bw;
  gl_Position = projectionMatrix * mvPosition;`,
      );
    };
    m.customProgramCacheKey = () => 'bend';
    return m;
  }

  // ------------------------------------------------------------------ build
  private buildSky() {
    const geo = this.track(new SphereGeometry(1200, 24, 16));
    const top = new Color(this.p['sky-top']);
    const bottom = new Color(this.p['sky-bottom']);
    const pos = geo.getAttribute('position');
    const col = new Float32Array(pos.count * 3);
    const c = new Color();
    for (let i = 0; i < pos.count; i++) {
      const t = Math.max(0, Math.min(1, pos.getY(i) / 1200));
      c.copy(bottom).lerp(top, Math.pow(t, 0.45));
      col.set([c.r, c.g, c.b], i * 3);
    }
    geo.setAttribute('color', new BufferAttribute(col, 3));
    const sky = new Mesh(geo, this.track(new MeshBasicMaterial({ vertexColors: true, side: BackSide, fog: false, depthWrite: false })));
    sky.renderOrder = -10;
    const sunMat = this.track(new MeshBasicMaterial({ color: new Color(this.p['sun']), fog: false, depthWrite: false }));
    const glowMat = this.track(new MeshBasicMaterial({ color: new Color(this.p['sun']), fog: false, transparent: true, opacity: 0.35, depthWrite: false }));
    const sun = new Mesh(this.track(new CircleGeometry(42, 10)), sunMat);
    const glow = new Mesh(this.track(new CircleGeometry(70, 10)), glowMat);
    sun.position.set(330, 300, -1000);
    glow.position.set(330, 300, -1001);
    const clouds = new Group();
    const cloudMat = this.track(new MeshLambertMaterial({ color: 0xffffff, flatShading: true, fog: false, emissive: 0xffffff, emissiveIntensity: 0.55 }));
    const cg = this.track(new IcosahedronGeometry(1, 0));
    const r = rng(7);
    for (let i = 0; i < 7; i++) {
      const cl = new Group();
      for (let k = 0; k < 3; k++) {
        const m = new Mesh(cg, cloudMat);
        m.scale.set(26 + r() * 22, 7 + r() * 5, 10);
        m.position.set(k * 24 - 24, r() * 6, 0);
        cl.add(m);
      }
      cl.position.set(-700 + i * 230 + r() * 80, 150 + r() * 140, -950);
      clouds.add(cl);
    }
    const g = new Group();
    g.add(sky, glow, sun, clouds);
    this.scene.add(g);
    this.follow.push(g);
  }

  private buildHills() {
    const layers: [string, number, number, number, number][] = [
      // colour, distance, peak height, haze, seed
      ['hill-1', 980, 120, 0.35, 11],
      ['hill-2', 840, 82, 0.18, 12],
      ['hill-3', 700, 52, 0.05, 13],
    ];
    const g = new Group();
    for (const [key, dist, h, haze, seed] of layers) {
      const r = rng(seed);
      const s = new Shape();
      const W = 2600;
      s.moveTo(-W / 2, -40);
      let x = -W / 2;
      while (x < W / 2) {
        const peak = h * (0.45 + r() * 0.55);
        const half = 90 + r() * 140;
        s.lineTo(x + half, peak);
        x += half * 2;
        s.lineTo(x, h * 0.12 * r());
      }
      s.lineTo(W / 2, -40);
      s.closePath();
      const c = new Color(this.p[key]).lerp(new Color(this.p['fog']), haze);
      const m = new Mesh(this.track(new ShapeGeometry(s)), this.track(new MeshBasicMaterial({ color: c, fog: false, depthWrite: false })));
      m.position.set(0, -2, -dist);
      m.renderOrder = -9;
      g.add(m);
    }
    this.scene.add(g);
    this.follow.push(g);
  }

  private buildGround() {
    const geo = this.track(new PlaneGeometry(3000, 3000));
    geo.rotateX(-Math.PI / 2);
    const m = new Mesh(geo, this.track(new MeshBasicMaterial({ color: new Color(this.p['verge']) })));
    m.position.y = -0.02;
    const g = new Group();
    g.add(m);
    this.scene.add(g);
    this.follow.push(g);
  }

  private buildRoad() {
    const parts: BufferGeometry[] = [];
    const edge = this.p['road-edge'] as string;
    const line = this.p['lane-line'] as string;
    parts.push(quad(-ROAD_HALF - 0.8, ROAD_HALF + 0.8, -SEG, 0, 0, edge));
    parts.push(quad(-ROAD_HALF, ROAD_HALF, -SEG, 0, 0.005, this.p['road'] as string));
    parts.push(quad(-ROAD_HALF, -ROAD_HALF + 0.16, -SEG, 0, 0.03, line), quad(ROAD_HALF - 0.16, ROAD_HALF, -SEG, 0, 0.03, line));
    for (const lx of [-LANE_W, 0, LANE_W]) {
      for (let z = 0; z > -SEG; z -= 9) parts.push(quad(lx - 0.08, lx + 0.08, z - 3, z, 0.03, line));
    }
    const geo = this.track(mergeGeometries(parts) as BufferGeometry);
    parts.forEach((p) => p.dispose());
    const mat = this.bendMat(this.track(new MeshBasicMaterial({ vertexColors: true })));
    for (let i = 0; i < NSEG; i++) {
      const m = new Mesh(geo, mat);
      m.frustumCulled = false;
      this.segments.push(m);
      this.scene.add(m);
    }
    // lane tints: faint lane colour along each lane (current lane stronger)
    const tg = this.track(new PlaneGeometry(LANE_W - 0.2, SEG * NSEG));
    tg.rotateX(-Math.PI / 2);
    ['a', 'b', 'c', 'd'].forEach((l, i) => {
      const m = new Mesh(tg, this.bendMat(this.track(new MeshBasicMaterial({ color: new Color(this.p[`lane-${l}`]), transparent: true, opacity: 0.07, depthWrite: false, polygonOffset: true, polygonOffsetFactor: -1 }))));
      m.position.set(laneX(i), 0.015, 0);
      m.renderOrder = 1;
      this.tints.push(m);
      this.scene.add(m);
    });
  }

  private pine(r: () => number, x: number, z: number, s: number): BufferGeometry[] {
    const shadeKey = r() < 0.5 ? 'pine' : 'pine-shade';
    const out: BufferGeometry[] = [colorize(place(new CylinderGeometry(0.18, 0.24, 1.2, 5), x, 0.6 * s, z, s, s, s), this.p['trunk'] as string)];
    const tiers: [number, number, number][] = [
      [1.6, 2.2, 1.9],
      [1.25, 1.9, 3.0],
      [0.85, 1.7, 4.0],
    ];
    tiers.forEach(([rad, h, y], i) => {
      const key = i === 1 ? (shadeKey === 'pine' ? 'pine-shade' : 'pine') : shadeKey;
      out.push(colorize(place(new ConeGeometry(rad, h, 6), x, y * s, z, s, s, s, 0, r() * Math.PI, 0), this.p[key] as string));
    });
    return out;
  }

  private buildPines() {
    const r = rng(42);
    const parts: BufferGeometry[] = [];
    for (let i = 0; i < 46; i++) {
      const side = i % 2 === 0 ? -1 : 1;
      const x = side * (ROAD_HALF + 4 + r() * 22);
      const z = -r() * BAND;
      parts.push(...this.pine(r, x, z, 0.9 + r() * 0.9));
    }
    for (let i = 0; i < 26; i++) {
      const side = i % 2 === 0 ? -1 : 1;
      parts.push(...this.pine(r, side * (34 + r() * 60), -r() * BAND, 1.2 + r() * 1.0));
    }
    const geo = this.track(mergeGeometries(parts) as BufferGeometry);
    parts.forEach((p) => p.dispose());
    geo.computeVertexNormals();
    const mat = this.bendMat(this.track(new MeshLambertMaterial({ vertexColors: true, flatShading: true })));
    for (let i = 0; i < 4; i++) {
      const m = new Mesh(geo, mat);
      m.frustumCulled = false;
      this.bands.push(m);
      this.scene.add(m);
    }
  }

  private buildBike() {
    const body = this.track(new MeshLambertMaterial({ color: new Color(this.p['bike-body']), flatShading: true }));
    const dark = this.track(new MeshLambertMaterial({ color: new Color(this.p['bike-dark']), flatShading: true }));
    const rider = this.track(new MeshLambertMaterial({ color: new Color(this.p['rider']), flatShading: true }));
    const light = this.track(new MeshBasicMaterial({ color: 0xffe9a8 }));
    const add = (parent: Group, g: BufferGeometry, m: Material, x: number, y: number, z: number, rx = 0) => {
      const mesh = new Mesh(this.track(g), m);
      mesh.position.set(x, y, z);
      mesh.rotation.x = rx;
      parent.add(mesh);
      return mesh;
    };
    const wheel = new CylinderGeometry(0.34, 0.34, 0.16, 8);
    wheel.rotateZ(Math.PI / 2);
    add(this.bike, wheel, dark, 0, 0.34, -0.72);
    add(this.bike, wheel.clone(), dark, 0, 0.34, 0.72);
    add(this.bike, new BoxGeometry(0.36, 0.34, 1.2), body, 0, 0.62, 0);
    add(this.bike, new BoxGeometry(0.46, 0.3, 0.5), body, 0, 0.9, -0.25);
    add(this.bike, new BoxGeometry(0.34, 0.14, 0.62), dark, 0, 0.86, 0.32);
    add(this.bike, new BoxGeometry(0.4, 0.26, 0.3), body, 0, 0.78, 0.72);
    add(this.bike, new BoxGeometry(0.16, 0.08, 0.04), light, 0, 0.8, 0.88);
    add(this.bike, new BoxGeometry(0.86, 0.06, 0.08), dark, 0, 1.08, -0.5);
    add(this.bike, new ConeGeometry(0.26, 0.5, 5), body, 0, 0.98, -0.62, -Math.PI / 2.4);
    // rider: legs, torso, arms, helmet with visor
    add(this.rider, new BoxGeometry(0.62, 0.22, 0.5), dark, 0, 0, 0.12);
    add(this.rider, new BoxGeometry(0.56, 0.62, 0.34), rider, 0, 0.38, 0.02, -0.25);
    add(this.rider, new BoxGeometry(0.16, 0.16, 0.6), rider, -0.33, 0.42, -0.3, 0.35);
    add(this.rider, new BoxGeometry(0.16, 0.16, 0.6), rider, 0.33, 0.42, -0.3, 0.35);
    add(this.rider, new IcosahedronGeometry(0.24, 0), body, 0, 0.86, -0.06);
    add(this.rider, new BoxGeometry(0.34, 0.1, 0.1), dark, 0, 0.88, -0.24);
    this.rider.position.set(0, 1.0, 0.25);
    this.bike.add(this.rider);
    const shadow = new Mesh(this.track(new CircleGeometry(0.7, 10)), this.track(new MeshBasicMaterial({ color: 0x000000, transparent: true, opacity: 0.12, depthWrite: false })));
    shadow.rotation.x = -Math.PI / 2;
    shadow.scale.set(0.55, 1.4, 1);
    shadow.position.y = 0.04;
    this.bike.add(shadow);
    this.bike.scale.setScalar(BIKE_SCALE);
    this.scene.add(this.bike);
  }

  // ------------------------------------------------------------------ gates and signs
  setGate(options: string[], z: number, curve = 0) {
    this.bendTarget = curve;
    this.clearGate();
    const group = new Group();
    const textures: Texture[] = [];
    const disp: { dispose(): void }[] = [];
    const t = <T extends { dispose(): void }>(d: T) => (disp.push(d), d instanceof Material ? this.bendMat(d) : d);
    const post = t(new MeshLambertMaterial({ color: new Color(this.p['gate-post']), flatShading: true }));
    const frame = t(new MeshLambertMaterial({ color: new Color(this.p['gate-frame']), flatShading: true, emissive: new Color(this.p['gate-frame']), emissiveIntensity: 0.25 }));
    for (const sx of [-1, 1]) {
      const m = new Mesh(t(new BoxGeometry(0.5, BEAM_Y + 0.4, 0.5)), post);
      m.position.set(sx * (ROAD_HALF + 0.55), (BEAM_Y + 0.4) / 2, 0);
      group.add(m);
    }
    for (const lx of [-LANE_W, 0, LANE_W]) {
      const m = new Mesh(t(new BoxGeometry(0.16, PANEL_Y - PANEL_H / 2, 0.16)), post);
      m.position.set(lx, (PANEL_Y - PANEL_H / 2) / 2, 0);
      group.add(m);
    }
    const beam = new Mesh(t(new BoxGeometry(ROAD_HALF * 2 + 1.8, 0.9, 0.7)), frame);
    beam.position.set(0, BEAM_Y, 0);
    group.add(beam);
    const panels: Mesh[] = [];
    const outlines: Mesh[] = [];
    const pg = t(new PlaneGeometry(PANEL_W, PANEL_H));
    const og = t(new PlaneGeometry(PANEL_W + 0.2, PANEL_H + 0.2));
    options.forEach((text, i) => {
      const l = 'abcd'[i] as string;
      const tex = panelTexture(text, this.p[`lane-${l}`] as string, this.p[`lane-${l}-ink`] as string);
      textures.push(tex);
      const panel = new Mesh(pg, t(new MeshBasicMaterial({ map: tex, transparent: true })));
      panel.position.set(laneX(i), PANEL_Y, 0.42);
      const outline = new Mesh(og, t(new MeshBasicMaterial({ color: 0xffffff })));
      outline.position.set(laneX(i), PANEL_Y, 0.38);
      outline.visible = false;
      panels.push(panel);
      outlines.push(outline);
      group.add(panel, outline);
    });
    const ag = t(new BufferGeometry());
    ag.setAttribute('position', new Float32BufferAttribute([-0.6, 0, 1.2, 0.6, 0, 1.2, 0, 0, 0.2], 3));
    const arrow = new Mesh(ag, t(new MeshBasicMaterial({ color: 0xffffff, polygonOffset: true, polygonOffsetFactor: -2 })));
    arrow.position.y = 0.06;
    arrow.renderOrder = 2;
    group.add(arrow);
    group.position.z = z;
    this.scene.add(group);
    this.gate = { group, z, panels, outlines, arrow, disp: [...disp, ...textures], hidden: new Set() };
  }

  /** Visual gate position during the approach (world-fixed once the game stops calling this). */
  placeGate(z: number) {
    if (this.gate) this.gate.z = this.gate.group.position.z = z;
  }

  clearGate() {
    if (!this.gate) return;
    this.scene.remove(this.gate.group);
    for (const d of this.gate.disp) d.dispose();
    this.gate = null;
  }

  showSign(limit: number, z: number, curve = 0) {
    void curve;
    this.clearSign();
    const tex = signTexture(limit, this.p['sign-ring'] as string, this.p['face'] as string, this.p['sign-ink'] as string);
    const group = new Group();
    const pole = new Mesh(new CylinderGeometry(0.06, 0.06, 2.4, 6), this.bendMat(new MeshLambertMaterial({ color: new Color(this.p['gate-post']) })));
    pole.position.y = 1.2;
    const disc = new Mesh(new CircleGeometry(0.75, 24), this.bendMat(new MeshBasicMaterial({ map: tex })));
    disc.position.y = 2.9;
    const back = new Mesh(new CircleGeometry(0.77, 24), this.bendMat(new MeshLambertMaterial({ color: 0xb8c2cc })));
    back.position.set(0, 2.9, -0.02);
    back.rotation.y = Math.PI;
    group.add(pole, disc, back);
    group.position.set(-(ROAD_HALF + 2.4), 0, z);
    group.rotation.y = 0.25;
    this.scene.add(group);
    this.sign = { group, tex, z, age: 0 };
  }

  private clearSign() {
    if (!this.sign) return;
    this.scene.remove(this.sign.group);
    this.sign.group.traverse((o) => {
      if (o instanceof Mesh) {
        o.geometry.dispose();
        (o.material as Material).dispose();
      }
    });
    this.sign.tex.dispose();
    this.sign = null;
  }

  /** Play the gate pass-through for the API's outcome (lane chosen, whether it was right). */
  outcome(lane: number, correct: boolean, correctLane: number, reduced: boolean) {
    const g = this.gate;
    this.flash = { lane, t: 0 };
    if (g) {
      const panel = g.panels[lane];
      if (panel) {
        const origin = new Vector3();
        panel.getWorldPosition(origin);
        if (!reduced) this.burst(origin, correct ? (this.p['shard-ok'] as string) : (this.p['shard-fail'] as string));
        g.hidden.add(lane);
      }
      if (!correct) this.correctHi = { lane: correctLane, t: 0 };
    }
    if (correct) this.ringT = 0;
    else if (!reduced) {
      this.wobbleT = 0;
      this.shakeT = 0;
    }
  }

  private burst(origin: Vector3, hex: string) {
    this.shardMat.color.set(hex);
    this.shardMat.emissive.set(hex);
    this.shardMat.emissiveIntensity = 0.3;
    this.shards = [];
    const r = rng(Math.floor(this.time * 1000));
    for (let i = 0; i < 24; i++) {
      this.shards.push({
        life: 0,
        p: origin.clone().add(new Vector3((r() - 0.5) * PANEL_W, (r() - 0.5) * PANEL_H, 0)),
        v: new Vector3((r() - 0.5) * 9, 2 + r() * 6, -4 - r() * 10),
        r: new Vector3(r() * 6, r() * 6, r() * 6),
        w: new Vector3((r() - 0.5) * 12, (r() - 0.5) * 12, (r() - 0.5) * 12),
      });
    }
  }

  // ------------------------------------------------------------------ per frame
  update(dt: number, f: { bikeZ: number; gateZ?: number | null; lane: number; speed: number; boosting: boolean; reduced: boolean; over: boolean; ghostZ?: number | null; ghostLane?: number }) {
    this.time += dt;
    // bend eases toward the open gate's curve; a tight curve while blitzing makes the bike skid (visual only)
    this.bendU.value += (BEND * this.bendTarget - this.bendU.value) * (1 - Math.exp(-dt / 0.8));
    if (f.boosting && !this.wasBoosting && Math.abs(this.bendTarget) > 0.6 && !f.reduced) this.wobbleT = 0;
    this.wasBoosting = f.boosting;
    // lane tween (~180 ms) with lean into the change (up to 14 deg)
    const target = laneX(f.lane);
    const k = 1 - Math.exp(-dt / 0.06);
    const nx = this.x + (target - this.x) * k;
    this.vx = dt > 0 ? (nx - this.x) / dt : 0;
    this.x = nx;
    const leanTarget = Math.max(-0.245, Math.min(0.245, -this.vx * 0.012));
    this.lean += (leanTarget - this.lean) * (1 - Math.exp(-dt / 0.05));
    this.camX += (this.x - this.camX) * (1 - Math.exp(-dt / 0.06));
    let roll = this.lean;
    if (this.wobbleT >= 0) {
      this.wobbleT += dt;
      const t = this.wobbleT / 0.5;
      roll += t < 1 ? 0.17 * Math.sin(t * Math.PI * 6) * (1 - t) : 0;
      if (t >= 1) this.wobbleT = -1;
    }
    this.tuck += ((f.boosting ? 1 : 0) - this.tuck) * (1 - Math.exp(-dt / 0.12));
    this.bike.position.set(this.x, 0, f.bikeZ);
    this.bike.rotation.z = this.rig ? roll * 0.25 : roll;
    this.rider.rotation.x = -0.35 * this.tuck;
    this.rider.position.y = 1.0 - 0.12 * this.tuck;

    if (this.rig) {
      // VR: the rig rides the bike (lane tween only; no roll, shake or FOV kick)
      this.camX = this.x;
      this.rig.position.set(this.x, VR_EYE_Y, f.bikeZ + VR_EYE_BACK);
      this.camZU.value = this.rig.position.z;
      for (const g of this.follow) g.position.set(this.x * 0.9, 0, this.rig.position.z);
    } else this.chaseCamera(dt, f);
    this.updateGhost(dt, f.ghostZ ?? null, f.ghostLane ?? 0);
    this.wild?.update(dt, f.bikeZ, f.reduced);

    // endless world: recycle road segments and pine bands around the bike
    const base = Math.floor(f.bikeZ / SEG) * SEG;
    this.segments.forEach((m, i) => (m.position.z = base + SEG * 2 - i * SEG));
    const bb = Math.floor(f.bikeZ / BAND) * BAND;
    this.bands.forEach((m, i) => (m.position.z = bb + BAND - i * BAND));
    for (const t of this.tints) t.position.z = f.bikeZ - (SEG * NSEG) / 2 + SEG * 2;
    this.tints.forEach((t, i) => ((t.material as MeshBasicMaterial).opacity = i === f.lane ? 0.15 : 0.07));
    this.updateGate(dt, f);
  }

  private chaseCamera(dt: number, f: { bikeZ: number; boosting: boolean; reduced: boolean }) {
    // camera: chase, x follows lane (damped), FOV kick when boosting
    const fovTarget = FOV + (f.boosting && !f.reduced ? 4 : 0);
    this.fov += (fovTarget - this.fov) * (1 - Math.exp(-dt / 0.15));
    this.camera.fov = this.fov;
    this.camera.updateProjectionMatrix();
    let sx = 0;
    let sy = 0;
    if (this.shakeT >= 0) {
      this.shakeT += dt;
      const a = this.shakeT < 0.35 ? 0.06 * (1 - this.shakeT / 0.35) : 0;
      sx = Math.sin(this.time * 90) * a;
      sy = Math.cos(this.time * 77) * a;
      if (this.shakeT >= 0.35) this.shakeT = -1;
    }
    this.camera.position.set(this.camX + sx, CAM_UP + sy, f.bikeZ + CAM_BACK);
    this.camZU.value = this.camera.position.z;
    // camera yaws into the bend (up to ~6 deg): look at where the bent road is 22 m ahead
    const la = LOOK_AHEAD + CAM_BACK;
    this.camera.lookAt(this.camX + this.bendU.value * la * la, LOOK_Y, f.bikeZ - LOOK_AHEAD);
    for (const g of this.follow) g.position.set(this.camera.position.x * 0.9, 0, this.camera.position.z);
  }

  private updateGate(dt: number, f: { bikeZ: number; gateZ?: number | null; lane: number; reduced: boolean }) {
    // gate: scale-in 0.85 -> 1 between 90 and 60 m, current lane outline + arrow, dim others
    if (f.gateZ != null) this.placeGate(f.gateZ);
    const g = this.gate;
    if (g) {
      const ahead = f.bikeZ - g.z;
      const s = ahead > 70 ? 0.9 : ahead < 45 ? 1 : 0.9 + (0.1 * (70 - ahead)) / 25;
      g.group.scale.setScalar(s);
      g.panels.forEach((p, i) => {
        const m = p.material as MeshBasicMaterial;
        const hidden = g.hidden.has(i) && (!this.flash || this.flash.lane !== i || this.flash.t > 0.12);
        if (f.reduced && g.hidden.has(i)) m.opacity = Math.max(0, 1 - (this.flash?.t ?? 1) / 0.2);
        else m.opacity = hidden ? 0 : 1;
        const flashing = this.flash && this.flash.lane === i && this.flash.t < 0.08;
        const b = flashing ? 2.2 : i === f.lane ? 1 : 0.92;
        m.color.setScalar(b);
        g.outlines[i]!.visible = !hidden && (i === f.lane || this.correctHi?.lane === i);
        (g.outlines[i]!.material as MeshBasicMaterial).color.set(this.correctHi?.lane === i ? (this.p['success'] as string) : (this.p['face'] as string));
      });
      g.arrow.position.x = laneX(f.lane);
      g.arrow.visible = ahead > 0;
      if (ahead < -25) this.clearGate();
    }
    if (this.flash) this.flash.t += dt;
    if (this.correctHi) {
      this.correctHi.t += dt;
      if (this.correctHi.t > 1.2) this.correctHi = null;
    }

    // sign: pop 0.6 -> 1 over 220 ms (ease-pop), passes by, then removed
    if (this.sign) {
      this.sign.age += dt;
      const t = Math.min(1, this.sign.age / 0.22);
      const pop = f.reduced ? 1 : 0.6 + 0.4 * (1 + 2.2 * Math.pow(t - 1, 3) + 1.2 * Math.pow(t - 1, 2));
      this.sign.group.scale.setScalar(Math.min(1.06, pop));
      if (f.bikeZ - this.sign.z < -20) this.clearSign();
    }

    // success ring
    if (this.ringT >= 0) {
      this.ringT += dt;
      const t = this.ringT / 0.5;
      (this.ring.material as MeshBasicMaterial).opacity = t < 1 ? 0.8 * (1 - t) : 0;
      this.ring.scale.setScalar(1 + t);
      this.ring.position.set(this.x, 0.06, f.bikeZ);
      if (t >= 1) this.ringT = -1;
    }

    // shards: ballistic with gravity, fade out by ~0.9 s
    let n = 0;
    for (const s of this.shards) {
      s.life += dt;
      if (s.life > 0.9) continue;
      s.v.y -= 14 * dt;
      s.p.addScaledVector(s.v, dt);
      s.r.addScaledVector(s.w, dt);
      this.tmp.position.copy(s.p);
      this.tmp.rotation.set(s.r.x, s.r.y, s.r.z);
      this.tmp.scale.setScalar(Math.max(0.01, 1 - s.life / 0.9));
      this.tmp.updateMatrix();
      this.shardMesh.setMatrixAt(n++, this.tmp.matrix);
    }
    this.shardMesh.count = n;
    this.shardMesh.instanceMatrix.needsUpdate = true;
  }

  // ------------------------------------------------------------------ PB ghost rider
  private buildGhost() {
    const col = new Color(this.p['ghost'] ?? '#7fd6ff');
    const alpha = Number(this.p['ghost-alpha']) || 0.38;
    const mats: MeshBasicMaterial[] = [];
    const group = new Group();
    this.bike.traverse((o) => {
      if (o instanceof Mesh && o.geometry.type !== 'CircleGeometry') {
        const m = this.bendMat(this.track(new MeshBasicMaterial({ color: col, transparent: true, opacity: alpha, depthWrite: false })));
        mats.push(m);
        const g = new Mesh(o.geometry, m);
        o.updateWorldMatrix(true, false);
        const local = new Matrix4().copy(this.bike.matrixWorld).invert().multiply(o.matrixWorld);
        g.applyMatrix4(local);
        group.add(g);
      }
    });
    group.scale.setScalar(this.bikeScale);
    group.visible = false;
    this.scene.add(group);
    this.ghost = { group, mats };
  }

  private updateGhost(dt: number, z: number | null, lane: number) {
    if (z == null) {
      if (this.ghost) this.ghost.group.visible = false;
      return;
    }
    if (!this.ghost) {
      this.bike.position.set(0, 0, 0);
      this.bike.rotation.set(0, 0, 0);
      this.bike.scale.setScalar(1);
      this.bike.updateMatrixWorld(true);
      this.buildGhost();
      this.bike.scale.setScalar(this.bikeScale);
    }
    const g = this.ghost as { group: Group };
    this.ghostX += (laneX(lane) - this.ghostX) * (1 - Math.exp(-dt / 0.2));
    g.group.position.set(this.ghostX, 0, z);
    g.group.visible = true;
  }

  /** Screen position (CSS px) of the ghost's "Best" label, or null when hidden or farther than 60 m. */
  ghostLabel(w: number, h: number, bikeZ: number): { x: number; y: number } | null {
    const g = this.ghost?.group;
    if (!g || !g.visible || Math.abs(bikeZ - g.position.z) > 60 || g.position.z > bikeZ + 1) return null;
    const v = new Vector3(g.position.x + this.bendU.value * (this.camZU.value - g.position.z) ** 2, 1.9, g.position.z).project(this.camera);
    if (v.z > 1) return null;
    return { x: ((v.x + 1) / 2) * w, y: ((1 - v.y) / 2) * h };
  }

  render() {
    this.renderer.render(this.scene, this.camera);
  }

  resize(w: number, h: number) {
    if (this.renderer.xr.isPresenting) return; // the XR framebuffer is sized by the headset
    this.renderer.setPixelRatio(Math.min(window.devicePixelRatio || 1, 2));
    this.renderer.setSize(w, h, false);
    this.camera.aspect = w / Math.max(1, h);
    this.camera.updateProjectionMatrix();
  }

  dispose() {
    this.renderer.setAnimationLoop(null);
    this.wild?.dispose();
    this.clearGate();
    this.clearSign();
    for (const d of this.disposables) d.dispose();
    this.disposables = [];
    this.renderer.dispose();
    this.renderer.forceContextLoss();
  }
}
