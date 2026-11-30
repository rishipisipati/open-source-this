// Canvas textures for the Ride scene: gate option panels and the speed-limit sign.
// v2 panel: 3.2 x 2.1 m drawn as 256 x 168 design px at SCALE x; answer text only (no lane letters).
import { CanvasTexture, SRGBColorSpace, LinearMipmapLinearFilter, LinearFilter } from 'three';

export const PANEL_W = 256;
export const PANEL_H = 168;
const SCALE = 3;
const PAD = 12;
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

/** Spec-v2 sizing: <=10 chars 52, 11-24: 40, 25-44: 32, 45-64: 26, 65-80: 22; max 3 lines, balanced;
 *  longer or not fitting: 20 px, 4 lines (then smaller only if it still overflows). Never truncate. */
export function fitOption(ctx: CanvasRenderingContext2D, text: string, maxW: number, maxH: number): TextFit {
  const n = text.length;
  const start = n <= 10 ? 52 : n <= 24 ? 40 : n <= 44 ? 32 : n <= 64 ? 26 : n <= 80 ? 22 : 20;
  for (let size = start; size >= 12; size -= size > 22 ? 2 : 1) {
    ctx.font = `600 ${size}px ${DISPLAY_FONT}`;
    const lines = balanced(ctx, text, maxW);
    const maxLines = size > 20 ? 3 : 4;
    if (lines.length <= maxLines && lines.length * size * 1.12 <= maxH + 1) return { size, lines };
  }
  const size = 12;
  ctx.font = `600 ${size}px ${DISPLAY_FONT}`;
  return { size, lines: balanced(ctx, text, maxW) };
}

export function panelTexture(text: string, fill: string, ink: string): CanvasTexture {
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
  ctx.fillStyle = shade(fill, 0.12);
  ctx.beginPath();
  ctx.moveTo(0, 0);
  ctx.lineTo(W * 0.9, 0);
  ctx.lineTo(0, H * 1.05);
  ctx.closePath();
  ctx.fill();
  ctx.fillStyle = shade(fill, -0.08);
  ctx.beginPath();
  ctx.moveTo(W, 0);
  ctx.lineTo(W, H);
  ctx.lineTo(W * 0.62, H);
  ctx.closePath();
  ctx.fill();
  ctx.fillStyle = shade(fill, -0.22);
  ctx.fillRect(0, H * 0.95, W, H * 0.05);
  // answer text, centred vertically
  const areaH = H * 0.95 - PAD * 2;
  const fit = fitOption(ctx, text, W - PAD * 2, areaH);
  ctx.font = `600 ${fit.size}px ${DISPLAY_FONT}`;
  ctx.fillStyle = ink;
  ctx.textAlign = 'center';
  ctx.textBaseline = 'middle';
  const lh = fit.size * 1.12;
  const y0 = PAD + (areaH - lh * fit.lines.length) / 2 + lh / 2;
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
