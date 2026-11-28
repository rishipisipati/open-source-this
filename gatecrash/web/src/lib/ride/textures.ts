// Canvas textures for the Ride scene: gate option panels and the speed-limit sign.
// Panel layout follows the spec in design px for a 240 x 136 panel (3.0 x 1.7 m), drawn at SCALE x.
import { CanvasTexture, SRGBColorSpace, LinearMipmapLinearFilter, LinearFilter } from 'three';

export const PANEL_W = 200;
export const PANEL_H = 113;
const SCALE = 4;
const PAD = 9;
const BADGE_R = 18;
export const DISPLAY_FONT = '"Fredoka Variable", "Fredoka", ui-rounded, system-ui, sans-serif';

function shade(hex: string, amt: number): string {
  // amt > 0 lightens toward white, < 0 darkens toward black (display-only colour math).
  const n = parseInt(hex.replace('#', '').slice(0, 6), 16);
  const ch = [(n >> 16) & 255, (n >> 8) & 255, n & 255].map((c) => Math.round(amt >= 0 ? c + (255 - c) * amt : c * (1 + amt)));
  return `rgb(${ch[0]},${ch[1]},${ch[2]})`;
}

/** Greedy wrap of words into lines no wider than `max` (breaks over-long words by characters). */
function wrap(ctx: CanvasRenderingContext2D, text: string, max: number): string[] {
  const words = text.split(/\s+/).filter(Boolean);
  const lines: string[] = [];
  let cur = '';
  for (const w0 of words) {
    let w = w0;
    while (ctx.measureText(w).width > max) {
      // split a word that cannot fit on its own line
      let k = w.length - 1;
      while (k > 1 && ctx.measureText(w.slice(0, k)).width > max) k--;
      if (cur) {
        lines.push(cur);
        cur = '';
      }
      lines.push(w.slice(0, k));
      w = w.slice(k);
    }
    const t = cur ? `${cur} ${w}` : w;
    if (ctx.measureText(t).width <= max) cur = t;
    else {
      if (cur) lines.push(cur);
      cur = w;
    }
  }
  if (cur) lines.push(cur);
  return lines.length ? lines : [''];
}

/** Balanced wrap: the narrowest width that keeps the greedy line count. */
function balanced(ctx: CanvasRenderingContext2D, text: string, max: number): string[] {
  const base = wrap(ctx, text, max);
  if (base.length < 2) return base;
  let lo = max / 2;
  let hi = max;
  for (let i = 0; i < 10; i++) {
    const mid = (lo + hi) / 2;
    if (wrap(ctx, text, mid).length > base.length) lo = mid;
    else hi = mid;
  }
  return wrap(ctx, text, hi);
}

export interface TextFit {
  size: number;
  lines: string[];
}

/** Spec sizing: <=12 chars 40, 13-30: 28, 31-55: 22, 56-80: 18; max 3 lines; then 16 px and 4 lines; never truncate. */
export function fitOption(ctx: CanvasRenderingContext2D, text: string, maxW: number, maxH: number): TextFit {
  const n = text.length;
  const start = n <= 12 ? 40 : n <= 30 ? 28 : n <= 55 ? 22 : 18;
  // step down gently from the spec size so a 2-line option keeps a large size
  const sizes: number[] = [];
  for (let s = start; s >= 12; s -= s > 20 ? 2 : 1) sizes.push(s);
  for (const size of sizes) {
    ctx.font = `600 ${size}px ${DISPLAY_FONT}`;
    const lines = balanced(ctx, text, maxW);
    const maxLines = size >= 18 ? 3 : 4;
    if (lines.length <= maxLines && lines.length * size * 1.15 <= maxH + 1) return { size, lines };
  }
  const size = 12;
  ctx.font = `600 ${size}px ${DISPLAY_FONT}`;
  return { size, lines: balanced(ctx, text, maxW) };
}

export function panelTexture(text: string, letter: string, fill: string, ink: string, face: string, badgeInk: string): CanvasTexture {
  const c = document.createElement('canvas');
  c.width = PANEL_W * SCALE;
  c.height = PANEL_H * SCALE;
  const ctx = c.getContext('2d') as CanvasRenderingContext2D;
  ctx.scale(SCALE, SCALE);
  const W = PANEL_W;
  const H = PANEL_H;
  ctx.fillStyle = fill;
  ctx.fillRect(0, 0, W, H);
  // facets: lighter upper-left triangle, darker right triangle, bottom shadow strip
  ctx.fillStyle = shade(fill, 0.14);
  ctx.beginPath();
  ctx.moveTo(0, 0);
  ctx.lineTo(W * 0.9, 0);
  ctx.lineTo(0, H * 1.05);
  ctx.closePath();
  ctx.fill();
  ctx.fillStyle = shade(fill, -0.1);
  ctx.beginPath();
  ctx.moveTo(W, 0);
  ctx.lineTo(W, H);
  ctx.lineTo(W * 0.62, H);
  ctx.closePath();
  ctx.fill();
  ctx.fillStyle = shade(fill, -0.22);
  ctx.fillRect(0, H * 0.94, W, H * 0.06);
  // letter badge
  const cy = PAD + BADGE_R - 4;
  ctx.fillStyle = face;
  ctx.beginPath();
  ctx.arc(W / 2, cy, BADGE_R, 0, Math.PI * 2);
  ctx.fill();
  ctx.fillStyle = badgeInk;
  ctx.font = `700 23px ${DISPLAY_FONT}`;
  ctx.textAlign = 'center';
  ctx.textBaseline = 'middle';
  ctx.fillText(letter, W / 2, cy + 1.5);
  // option text in the area below the badge
  const top = cy + BADGE_R + 4;
  const areaH = H * 0.94 - top - 4;
  const fit = fitOption(ctx, text, W - PAD * 2, areaH);
  ctx.font = `600 ${fit.size}px ${DISPLAY_FONT}`;
  ctx.fillStyle = ink;
  const lh = fit.size * 1.15;
  const y0 = top + (areaH - lh * fit.lines.length) / 2 + lh / 2;
  fit.lines.forEach((l, i) => ctx.fillText(l, W / 2, y0 + i * lh));
  return finish(c);
}

export function signTexture(limit: number, ring: string, face: string, ink: string): CanvasTexture {
  const S = 256;
  const c = document.createElement('canvas');
  c.width = S;
  c.height = S;
  const ctx = c.getContext('2d') as CanvasRenderingContext2D;
  ctx.fillStyle = ring;
  ctx.beginPath();
  ctx.arc(S / 2, S / 2, S / 2 - 2, 0, Math.PI * 2);
  ctx.fill();
  ctx.fillStyle = face;
  ctx.beginPath();
  ctx.arc(S / 2, S / 2, S / 2 - 30, 0, Math.PI * 2);
  ctx.fill();
  ctx.fillStyle = ink;
  ctx.font = `700 ${limit >= 100 ? 92 : 112}px ${DISPLAY_FONT}`;
  ctx.textAlign = 'center';
  ctx.textBaseline = 'middle';
  ctx.fillText(String(limit), S / 2, S / 2 + 6);
  return finish(c);
}

function finish(c: HTMLCanvasElement): CanvasTexture {
  const t = new CanvasTexture(c);
  t.colorSpace = SRGBColorSpace;
  t.anisotropy = 4;
  t.minFilter = LinearMipmapLinearFilter;
  t.magFilter = LinearFilter;
  return t;
}
