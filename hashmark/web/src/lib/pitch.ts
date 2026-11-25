// Canvas drawing of the simulator pitch (display only). Colours come from tokens via CSS variables.
import type { Pose } from './sim';

const W = 10500;
const H = 6800;

function tok(el: Element, name: string): string {
  return getComputedStyle(el).getPropertyValue(`--u-${name}`).trim();
}

export function drawPitch(cv: HTMLCanvasElement, pose: Pose | null, dim = false) {
  const ctx = cv.getContext('2d');
  if (!ctx) return;
  const dpr = window.devicePixelRatio || 1;
  const cw = cv.clientWidth;
  const ch = cv.clientHeight;
  if (cv.width !== Math.round(cw * dpr) || cv.height !== Math.round(ch * dpr)) {
    cv.width = Math.round(cw * dpr);
    cv.height = Math.round(ch * dpr);
  }
  ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
  // fit 105 x 68 m with a margin inside the 16:9 stage
  const margin = 12;
  const s = Math.min((cw - margin * 2) / W, (ch - margin * 2) / H);
  const ox = (cw - W * s) / 2;
  const oy = (ch - H * s) / 2;
  const X = (x: number) => ox + x * s;
  const Y = (y: number) => oy + y * s;
  const grass = tok(cv, 'pitch-grass');
  const alt = tok(cv, 'pitch-grass-alt');
  const line = tok(cv, 'pitch-line');
  ctx.fillStyle = grass;
  ctx.fillRect(0, 0, cw, ch);
  ctx.fillStyle = alt;
  for (let i = 0; i < 14; i += 2) ctx.fillRect(X((W / 14) * i), Y(0), (W / 14) * s, H * s);
  ctx.strokeStyle = line;
  ctx.lineWidth = 2;
  ctx.strokeRect(X(0), Y(0), W * s, H * s);
  ctx.beginPath();
  ctx.moveTo(X(W / 2), Y(0));
  ctx.lineTo(X(W / 2), Y(H));
  ctx.stroke();
  ctx.beginPath();
  ctx.arc(X(W / 2), Y(H / 2), 915 * s, 0, Math.PI * 2);
  ctx.stroke();
  for (const side of [0, 1]) {
    const bx = side ? W - 1650 : 0;
    ctx.strokeRect(X(bx), Y(H / 2 - 2016), 1650 * s, 4032 * s);
    const sx = side ? W - 550 : 0;
    ctx.strokeRect(X(sx), Y(H / 2 - 916), 550 * s, 1832 * s);
    ctx.strokeRect(X(side ? W : -200), Y(H / 2 - 366), 200 * s, 732 * s);
  }
  if (!pose) return;
  const home = tok(cv, 'pitch-home');
  const away = tok(cv, 'pitch-away');
  const ball = tok(cv, 'pitch-ball');
  const ink = tok(cv, 'code-ink');
  const ring = tok(cv, 'playhead');
  const r = Math.max(7, cw / 64);
  ctx.font = `600 ${Math.max(7, r * 0.8)}px "JetBrains Mono Variable", monospace`;
  ctx.textAlign = 'center';
  ctx.textBaseline = 'middle';
  for (let e = 0; e < 22; e++) {
    const x = pose.xy[e * 2];
    const y = pose.xy[e * 2 + 1];
    if (x == null || y == null || Number.isNaN(x) || Number.isNaN(y)) continue;
    const isHome = e < 11;
    ctx.globalAlpha = dim ? 0.35 : 1;
    ctx.beginPath();
    ctx.arc(X(x), Y(y), r, 0, Math.PI * 2);
    ctx.fillStyle = isHome ? home : away;
    ctx.fill();
    ctx.lineWidth = 1.5;
    ctx.strokeStyle = ink;
    ctx.setLineDash(isHome ? [] : [3, 2]);
    ctx.stroke();
    ctx.setLineDash([]);
    ctx.fillStyle = ink;
    ctx.fillText(String((e % 11) + 1), X(x), Y(y) + 0.5);
    if (pose.carrier === e && !dim) {
      ctx.beginPath();
      ctx.arc(X(x), Y(y), r + 4, 0, Math.PI * 2);
      ctx.lineWidth = 2;
      ctx.strokeStyle = ring;
      ctx.stroke();
    }
  }
  ctx.globalAlpha = 1;
  const bx = pose.xy[44];
  const by = pose.xy[45];
  if (bx != null && by != null && !Number.isNaN(bx) && !Number.isNaN(by) && !dim) {
    ctx.beginPath();
    ctx.arc(X(bx), Y(by), Math.max(4, r * 0.55), 0, Math.PI * 2);
    ctx.fillStyle = ball;
    ctx.fill();
    ctx.lineWidth = 1.5;
    ctx.strokeStyle = ink;
    ctx.stroke();
  }
}
