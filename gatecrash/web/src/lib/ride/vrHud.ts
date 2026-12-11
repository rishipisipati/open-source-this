// In-world HUD for the VR ride (no DOM in a headset). Two canvas panels parented to the scene's VR rig:
//  - dash: an instrument panel below eye level, over the handlebars (status, question, options, why banner)
//  - board: a large message board straight ahead (countdown, pause, bank cleared, ride over, errors)
// Each panel redraws only when its content signature changes. Purely visual: the server decides everything.
import { CanvasTexture, Group, LinearFilter, Mesh, MeshBasicMaterial, PlaneGeometry, SRGBColorSpace } from 'three';
import { DISPLAY_FONT } from './textures';
import type { Palette } from './scene';

export interface DashState {
  mode: 'classic' | 'speedrun';
  health: number | null;
  pips: number | null;
  streak: number;
  score: number;
  runText: string | null;
  progress: string | null;
  splitText: string | null;
  splitAhead: boolean;
  kmh: number;
  limit: number;
  stem: string | null;
  seq: number | null;
  options: string[];
  lane: number;
  committed: boolean;
  remaining: number;
  distance: number;
  why: string | null;
  hint: string | null;
}

export interface BoardState {
  title: string;
  lines?: string[];
  hint?: string;
  big?: boolean;
  tone?: 'normal' | 'good' | 'bad';
}

const DASH_W = 1024;
const DASH_H = 600;
const BOARD_W = 1024;
const BOARD_H = 512;

function wrapLines(ctx: CanvasRenderingContext2D, text: string, max: number): string[] {
  const words = text.split(/\s+/).filter(Boolean);
  const out: string[] = [];
  let cur = '';
  for (const w of words) {
    const t = cur ? `${cur} ${w}` : w;
    if (ctx.measureText(t).width <= max || !cur) cur = t;
    else {
      out.push(cur);
      cur = w;
    }
  }
  if (cur) out.push(cur);
  return out.length ? out : [''];
}

/** Largest font (start..min) whose wrapped text fits in maxLines and maxH. */
function fit(ctx: CanvasRenderingContext2D, text: string, maxW: number, maxH: number, start: number, min: number, weight = 600) {
  for (let size = start; size >= min; size -= 2) {
    ctx.font = `${weight} ${size}px ${DISPLAY_FONT}`;
    const lines = wrapLines(ctx, text, maxW);
    if (lines.length * size * 1.18 <= maxH) return { size, lines };
  }
  ctx.font = `${weight} ${min}px ${DISPLAY_FONT}`;
  return { size: min, lines: wrapLines(ctx, text, maxW) };
}

function roundRect(ctx: CanvasRenderingContext2D, x: number, y: number, w: number, h: number, r: number) {
  ctx.beginPath();
  ctx.moveTo(x + r, y);
  ctx.arcTo(x + w, y, x + w, y + h, r);
  ctx.arcTo(x + w, y + h, x, y + h, r);
  ctx.arcTo(x, y + h, x, y, r);
  ctx.arcTo(x, y, x + w, y, r);
  ctx.closePath();
}

class Panel {
  readonly canvas = document.createElement('canvas');
  readonly ctx: CanvasRenderingContext2D;
  readonly tex: CanvasTexture;
  readonly mesh: Mesh;
  private sig = '';

  constructor(w: number, h: number, metresW: number) {
    this.canvas.width = w;
    this.canvas.height = h;
    this.ctx = this.canvas.getContext('2d') as CanvasRenderingContext2D;
    this.tex = new CanvasTexture(this.canvas);
    this.tex.colorSpace = SRGBColorSpace;
    this.tex.minFilter = LinearFilter;
    this.tex.generateMipmaps = false;
    this.tex.anisotropy = 4;
    const mat = new MeshBasicMaterial({ map: this.tex, transparent: true, depthTest: false, depthWrite: false, fog: false, toneMapped: false });
    this.mesh = new Mesh(new PlaneGeometry(metresW, (metresW * h) / w), mat);
    this.mesh.renderOrder = 1000;
    this.mesh.frustumCulled = false;
  }

  /** Redraw when the signature changed; returns whether it did. */
  draw(sig: string, paint: (ctx: CanvasRenderingContext2D) => void): boolean {
    if (sig === this.sig) return false;
    this.sig = sig;
    this.ctx.clearRect(0, 0, this.canvas.width, this.canvas.height);
    paint(this.ctx);
    this.tex.needsUpdate = true;
    return true;
  }

  dispose() {
    this.tex.dispose();
    this.mesh.geometry.dispose();
    (this.mesh.material as MeshBasicMaterial).dispose();
  }
}

export class VrHud {
  private dash = new Panel(DASH_W, DASH_H, 0.92);
  private board = new Panel(BOARD_W, BOARD_H, 2.2);
  private lanes: { fill: string; ink: string }[];

  constructor(rig: Group, private p: Palette) {
    this.lanes = ['a', 'b', 'c', 'd'].map((l) => ({ fill: p[`lane-${l}`] ?? '#888', ink: p[`lane-${l}-ink`] ?? '#fff' }));
    // dash: ~20 deg below the eye, 0.95 m away, tilted to face the rider
    this.dash.mesh.position.set(0, -0.32, -0.88);
    this.dash.mesh.rotation.x = -0.35;
    // board: straight ahead and a little up, 2.8 m away
    this.board.mesh.position.set(0, 0.25, -2.8);
    this.dash.mesh.visible = false;
    this.board.mesh.visible = false;
    rig.add(this.dash.mesh, this.board.mesh);
  }

  setDash(s: DashState | null) {
    this.dash.mesh.visible = s != null;
    if (!s) return;
    this.dash.draw(JSON.stringify(s), (ctx) => this.paintDash(ctx, s));
  }

  setBoard(b: BoardState | null) {
    this.board.mesh.visible = b != null;
    if (!b) return;
    this.board.draw(JSON.stringify(b), (ctx) => this.paintBoard(ctx, b));
  }

  private paintDash(ctx: CanvasRenderingContext2D, s: DashState) {
    const W = DASH_W;
    const H = DASH_H;
    const pad = 22;
    // body
    ctx.fillStyle = 'rgba(14, 20, 32, 0.86)';
    roundRect(ctx, 0, 0, W, H, 36);
    ctx.fill();
    ctx.strokeStyle = 'rgba(255,255,255,0.18)';
    ctx.lineWidth = 4;
    ctx.stroke();

    // status row
    ctx.textBaseline = 'middle';
    const rowY = 44;
    ctx.font = `700 34px ${DISPLAY_FONT}`;
    ctx.textAlign = 'left';
    if (s.mode === 'speedrun') {
      ctx.fillStyle = '#ffffff';
      ctx.fillText(s.runText ?? '', pad + 8, rowY);
      let x = pad + 8 + ctx.measureText(s.runText ?? '').width + 22;
      ctx.font = `600 28px ${DISPLAY_FONT}`;
      ctx.fillStyle = '#b9c6d8';
      if (s.progress) {
        ctx.fillText(s.progress, x, rowY);
        x += ctx.measureText(s.progress).width + 22;
      }
      if (s.splitText) {
        ctx.fillStyle = s.splitAhead ? '#4ee39a' : '#ff8a7a';
        ctx.fillText(s.splitText, x, rowY);
      }
    } else if (s.health != null && s.pips != null) {
      for (let i = 0; i < s.pips; i++) {
        ctx.beginPath();
        ctx.arc(pad + 22 + i * 36, rowY, 13, 0, Math.PI * 2);
        ctx.fillStyle = i < s.health ? '#ff5d73' : 'rgba(255,255,255,0.16)';
        ctx.fill();
      }
      ctx.font = `600 28px ${DISPLAY_FONT}`;
      ctx.fillStyle = '#b9c6d8';
      ctx.fillText(`Streak ${s.streak}`, pad + 22 + s.pips * 36 + 10, rowY);
    }
    ctx.textAlign = 'right';
    ctx.font = `700 34px ${DISPLAY_FONT}`;
    ctx.fillStyle = '#ffffff';
    const speed = `${Math.round(s.kmh)} km/h`;
    ctx.fillText(speed, W - pad - 8, rowY);
    const sw = ctx.measureText(speed).width;
    ctx.font = `600 26px ${DISPLAY_FONT}`;
    ctx.fillStyle = '#b9c6d8';
    const lim = s.limit ? `limit ${s.limit}` : '';
    ctx.fillText(lim, W - pad - 8 - sw - 18, rowY);
    if (s.mode !== 'speedrun') {
      const lw = ctx.measureText(lim).width;
      ctx.fillStyle = '#ffd166';
      ctx.font = `700 30px ${DISPLAY_FONT}`;
      ctx.fillText(`${s.score} pts`, W - pad - 8 - sw - 18 - lw - 24, rowY);
    }

    // question card
    const qy = 84;
    const qh = 196;
    ctx.fillStyle = '#ffffff';
    roundRect(ctx, pad, qy, W - pad * 2, qh, 22);
    ctx.fill();
    if (s.stem) {
      const f = fit(ctx, s.stem, W - pad * 2 - 48, qh - 40, 46, 22);
      ctx.fillStyle = '#152033';
      ctx.textAlign = 'center';
      const lh = f.size * 1.18;
      const y0 = qy + (qh - lh * f.lines.length) / 2 + lh / 2;
      f.lines.forEach((l, i) => ctx.fillText(l, W / 2, y0 + i * lh));
      // distance to gate
      const frac = s.distance > 0 ? Math.max(0, Math.min(1, s.remaining / s.distance)) : 0;
      ctx.fillStyle = '#e3e8ef';
      ctx.fillRect(pad + 22, qy + qh - 12, W - pad * 2 - 44, 6);
      ctx.fillStyle = frac < 0.25 ? '#ff5d73' : '#3a86ff';
      ctx.fillRect(pad + 22, qy + qh - 12, (W - pad * 2 - 44) * frac, 6);
    }

    // options grid, or the why banner after a miss
    const oy = qy + qh + 14;
    const oh = H - oy - (s.hint ? 52 : pad);
    if (s.why) {
      ctx.fillStyle = '#ffe1e1';
      roundRect(ctx, pad, oy, W - pad * 2, oh, 22);
      ctx.fill();
      ctx.fillStyle = '#e5484d';
      ctx.fillRect(pad, oy + 14, 10, oh - 28);
      const f = fit(ctx, s.why, W - pad * 2 - 70, oh - 30, 36, 20);
      ctx.fillStyle = '#4a1012';
      ctx.textAlign = 'left';
      const lh = f.size * 1.18;
      const y0 = oy + (oh - lh * f.lines.length) / 2 + lh / 2;
      f.lines.forEach((l, i) => ctx.fillText(l, pad + 40, y0 + i * lh));
    } else if (s.options.length) {
      const gap = 12;
      const cw = (W - pad * 2 - gap) / 2;
      const ch = (oh - gap) / 2;
      s.options.forEach((o, i) => {
        const col = this.lanes[i] ?? { fill: '#888', ink: '#fff' };
        const x = pad + (i % 2) * (cw + gap);
        const y = oy + Math.floor(i / 2) * (ch + gap);
        const on = i === s.lane;
        ctx.globalAlpha = on ? 1 : 0.72;
        ctx.fillStyle = col.fill;
        roundRect(ctx, x, y, cw, ch, 18);
        ctx.fill();
        if (on) {
          ctx.strokeStyle = s.committed ? '#ffd166' : '#ffffff';
          ctx.lineWidth = 8;
          ctx.stroke();
        }
        ctx.globalAlpha = 1;
        ctx.fillStyle = col.ink;
        ctx.font = `700 26px ${DISPLAY_FONT}`;
        ctx.textAlign = 'left';
        ctx.fillText(String(i + 1), x + 16, y + 26);
        const f = fit(ctx, o, cw - 70, ch - 16, 32, 16);
        ctx.textAlign = 'center';
        const lh = f.size * 1.18;
        const y0 = y + (ch - lh * f.lines.length) / 2 + lh / 2;
        f.lines.forEach((l, k) => ctx.fillText(l, x + cw / 2 + 12, y0 + k * lh));
      });
    }
    if (s.hint) {
      ctx.font = `600 24px ${DISPLAY_FONT}`;
      ctx.fillStyle = '#b9c6d8';
      ctx.textAlign = 'center';
      ctx.fillText(s.hint, W / 2, H - 28);
    }
  }

  private paintBoard(ctx: CanvasRenderingContext2D, b: BoardState) {
    const W = BOARD_W;
    const H = BOARD_H;
    ctx.textAlign = 'center';
    ctx.textBaseline = 'middle';
    if (b.big) {
      // countdown: bare numerals with a shadow
      ctx.font = `700 300px ${DISPLAY_FONT}`;
      ctx.fillStyle = 'rgba(0,0,0,0.35)';
      ctx.fillText(b.title, W / 2 + 6, H / 2 + 14);
      ctx.fillStyle = '#ffffff';
      ctx.fillText(b.title, W / 2, H / 2 + 6);
      return;
    }
    ctx.fillStyle = 'rgba(14, 20, 32, 0.9)';
    roundRect(ctx, 8, 8, W - 16, H - 16, 40);
    ctx.fill();
    ctx.strokeStyle = b.tone === 'good' ? '#4ee39a' : b.tone === 'bad' ? '#ff5d73' : 'rgba(255,255,255,0.25)';
    ctx.lineWidth = 6;
    ctx.stroke();
    const lines = b.lines ?? [];
    ctx.font = `700 76px ${DISPLAY_FONT}`;
    ctx.fillStyle = '#ffffff';
    const titleY = lines.length ? 110 : H / 2 - (b.hint ? 40 : 0);
    ctx.fillText(b.title, W / 2, titleY);
    let y = 200;
    for (const l of lines) {
      const f = fit(ctx, l, W - 120, 120, 40, 22, 500);
      ctx.fillStyle = '#dbe4f0';
      for (const t of f.lines) {
        ctx.fillText(t, W / 2, y);
        y += f.size * 1.25;
      }
      y += 8;
    }
    if (b.hint) {
      ctx.font = `600 32px ${DISPLAY_FONT}`;
      ctx.fillStyle = '#ffd166';
      ctx.fillText(b.hint, W / 2, H - 60);
    }
  }

  dispose() {
    this.dash.mesh.removeFromParent();
    this.board.mesh.removeFromParent();
    this.dash.dispose();
    this.board.dispose();
  }
}
