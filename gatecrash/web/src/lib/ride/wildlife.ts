// Scenery wildlife (no collision, no sound): bird flocks crossing the sky, deer and rabbits on the verge,
// an occasional fox trotting alongside and a hawk circling high. Flat-shaded low poly (< 80 tris each),
// one InstancedMesh per species, at most 6 animals alive. Rarer on harder questions (frequency scale).
import { DoubleSide, FrontSide, type Side, BoxGeometry, BufferGeometry, Color, ConeGeometry, Float32BufferAttribute, InstancedMesh, Material, MeshLambertMaterial, Object3D, Scene, DynamicDrawUsage } from 'three';
import { mergeGeometries } from 'three/examples/jsm/utils/BufferGeometryUtils.js';
import type { Palette } from './scene';

type Kind = 'bird' | 'deer' | 'rabbit' | 'fox' | 'hawk';
interface Animal {
  kind: Kind;
  x: number;
  y: number;
  z: number;
  vx: number;
  vz: number;
  t: number;
  life: number;
  phase: number;
  trot: number;
}

const MAX = 6;
const ROAD_EDGE = 7.2;

function box(w: number, h: number, d: number, x: number, y: number, z: number): BufferGeometry {
  const g = new BoxGeometry(w, h, d);
  g.translate(x, y, z);
  return g.toNonIndexed();
}
function quadruped(s: number, longEars = false): BufferGeometry {
  const parts = [
    box(0.5 * s, 0.4 * s, 1.1 * s, 0, 0.8 * s, 0), // body (12 tris each box)
    box(0.3 * s, 0.32 * s, 0.4 * s, 0, 1.15 * s, -0.65 * s), // head
    box(0.12 * s, 0.75 * s, 0.12 * s, -0.16 * s, 0.38 * s, -0.4 * s),
    box(0.12 * s, 0.75 * s, 0.12 * s, 0.16 * s, 0.38 * s, 0.4 * s),
  ];
  if (longEars) parts.push(box(0.08 * s, 0.4 * s, 0.06 * s, 0, 1.45 * s, -0.6 * s));
  else parts.push(new ConeGeometry(0.12 * s, 0.3 * s, 3).translate(0, 1.0 * s, 0.6 * s).toNonIndexed());
  const g = mergeGeometries(parts) as BufferGeometry;
  parts.forEach((p) => p.dispose());
  g.computeVertexNormals();
  return g;
}
function bird(span: number): BufferGeometry {
  // V shape: 2 tris per wing + body
  const w = span / 2;
  const g = new BufferGeometry();
  g.setAttribute('position', new Float32BufferAttribute([0, 0, -0.3, -w, 0.25, 0.1, 0, 0, 0.3, 0, 0, -0.3, 0, 0, 0.3, w, 0.25, 0.1], 3));
  g.computeVertexNormals();
  return g;
}

export class Wildlife {
  private meshes: Record<Kind, InstancedMesh>;
  private animals: Animal[] = [];
  private tmp = new Object3D();
  private timers: Record<Kind, number> = { bird: 2, deer: 5, rabbit: 9, fox: 25, hawk: 30 };
  private seed = 1;
  private disp: { dispose(): void }[] = [];
  /** 1 easy, 0.7 medium, 0.4 hard (set per question by the screen). */
  frequency = 1;

  constructor(private scene: Scene, p: Palette, bend: <T extends Material>(m: T) => T) {
    const mat = (hex: string, side: Side = FrontSide) => {
      const m = bend(new MeshLambertMaterial({ color: new Color(hex), flatShading: true, side }));
      this.disp.push(m);
      return m;
    };
    const fox = new Color(p['trunk'] ?? '#8a5a3c').lerp(new Color('#ff8a3c'), 0.55).getStyle();
    const make = (g: BufferGeometry, m: Material, n: number) => {
      this.disp.push(g);
      const im = new InstancedMesh(g, m, n);
      im.instanceMatrix.setUsage(DynamicDrawUsage);
      im.count = 0;
      im.frustumCulled = false;
      scene.add(im);
      return im;
    };
    this.meshes = {
      bird: make(bird(1.2), mat(p['bike-dark'] ?? '#333', DoubleSide), MAX),
      hawk: make(bird(2.2), mat(p['trunk'] ?? '#5a3c2a', DoubleSide), 1),
      deer: make(quadruped(1.2), mat(p['trunk'] ?? '#8a5a3c'), 2),
      rabbit: make(quadruped(0.35, true), mat('#c9bba6'), 2),
      fox: make(quadruped(0.6), mat(fox), 1),
    };
  }

  private rnd() {
    this.seed = (this.seed * 16807) % 2147483647;
    return this.seed / 2147483647;
  }

  private spawn(kind: Kind, bikeZ: number) {
    if (this.animals.length >= MAX) return;
    const side = this.rnd() < 0.5 ? -1 : 1;
    const a: Animal = { kind, x: 0, y: 0, z: bikeZ - 140 - this.rnd() * 80, vx: 0, vz: 0, t: 0, life: 14, phase: this.rnd() * 6, trot: 0 };
    if (kind === 'bird') {
      const n = 3 + Math.floor(this.rnd() * 3);
      const y = 26 + this.rnd() * 14;
      for (let i = 0; i < n && this.animals.length < MAX; i++)
        this.animals.push({ ...a, x: -side * (60 + i * 2.5), y: y + (i % 2) * 1.5, z: a.z - i * 2, vx: side * 9, life: 16, phase: i });
      return;
    }
    if (kind === 'hawk') Object.assign(a, { x: 0, y: 55, life: 20 });
    else if (kind === 'fox') Object.assign(a, { x: side * (ROAD_EDGE + 3), z: bikeZ - 90, vz: -6, life: 18, trot: 1 });
    else Object.assign(a, { x: side * (ROAD_EDGE + 2 + this.rnd() * 6), trot: this.rnd() < 0.5 ? 1 : 0 });
    this.animals.push(a);
  }

  update(dt: number, bikeZ: number, reduced: boolean) {
    for (const k of Object.keys(this.timers) as Kind[]) {
      this.timers[k] -= dt * this.frequency;
      if (this.timers[k] <= 0) {
        this.spawn(k, bikeZ);
        const base = { bird: 8, deer: 12, rabbit: 12, fox: 40, hawk: 50 }[k];
        this.timers[k] = base * (0.75 + this.rnd() * 0.5);
      }
    }
    const motion = reduced ? 0 : 1;
    const counts: Record<Kind, number> = { bird: 0, deer: 0, rabbit: 0, fox: 0, hawk: 0 };
    this.animals = this.animals.filter((a) => {
      a.t += dt;
      if (a.t > a.life || a.z > bikeZ + 20) return false;
      const m = this.meshes[a.kind];
      const i = counts[a.kind];
      if (i >= m.instanceMatrix.count) return false;
      counts[a.kind] = i + 1;
      const tm = this.tmp;
      if (a.kind === 'bird') {
        a.x += a.vx * dt * (reduced ? 0.1 : 1);
        const flap = motion ? (Math.sin(a.t * 14 + a.phase) > 0 ? 1 : 0.35) : 1;
        tm.position.set(a.x, a.y, a.z);
        tm.rotation.set(0, a.vx > 0 ? -Math.PI / 2 : Math.PI / 2, 0);
        tm.scale.set(1, flap, 1);
      } else if (a.kind === 'hawk') {
        const ang = a.t * 0.4 * motion + a.phase;
        tm.position.set(Math.cos(ang) * 30, a.y, a.z + Math.sin(ang) * 30);
        tm.rotation.set(0, -ang, 0.3);
        tm.scale.setScalar(1);
      } else {
        // stand, then trot along the verge (never on the road); the fox trots parallel to the road
        const moving = motion && a.trot && a.t > 2;
        if (moving) a.z += (a.vz || -3) * dt;
        const bob = moving ? Math.abs(Math.sin(a.t * 10)) * 0.08 : 0;
        tm.position.set(a.x, bob, a.z);
        tm.rotation.set(0, a.kind === 'fox' || moving ? 0 : a.x > 0 ? -0.8 : 0.8, 0);
        tm.scale.setScalar(1);
      }
      tm.updateMatrix();
      m.setMatrixAt(i, tm.matrix);
      return true;
    });
    for (const k of Object.keys(this.meshes) as Kind[]) {
      const m = this.meshes[k];
      m.count = counts[k];
      m.instanceMatrix.needsUpdate = true;
    }
  }

  get alive(): number {
    return this.animals.length;
  }

  dispose() {
    for (const m of Object.values(this.meshes)) this.scene.remove(m);
    for (const d of this.disp) d.dispose();
  }
}
