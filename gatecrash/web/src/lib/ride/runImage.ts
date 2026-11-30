// "Save image": the run card drawn on a 1080 x 1350 canvas and downloaded as PNG (client-side only).
// Shows medal, time, bank, date and splits from the API's run summary; no username.
import type { RideSummary } from '../api/types';
import { MEDAL_NAME, runTime, deltaText } from '../game/speedrun';
import { DISPLAY_FONT } from './textures';

export function drawRunCard(sum: RideSummary, css: (name: string) => string): HTMLCanvasElement {
  const c = document.createElement('canvas');
  c.width = 1080;
  c.height = 1350;
  const ctx = c.getContext('2d');
  if (!ctx) throw new Error('no 2d context');
  const g = ctx.createLinearGradient(0, 0, 0, 1350);
  g.addColorStop(0, css('--scene-sky-top') || '#5fb4ff');
  g.addColorStop(1, css('--scene-sky-bottom') || '#d8f0ff');
  ctx.fillStyle = g;
  ctx.fillRect(0, 0, 1080, 1350);
  ctx.fillStyle = 'rgba(255,255,255,0.92)';
  ctx.beginPath();
  ctx.roundRect(70, 90, 940, 1170, 48);
  ctx.fill();
  const ink = '#14213d';
  const medal = sum.run.medal;
  ctx.textAlign = 'center';
  ctx.fillStyle = ink;
  ctx.font = `600 44px ${DISPLAY_FONT}`;
  ctx.fillText('GATECRASH SPEEDRUN', 540, 180);
  // medal hexagon
  const cx = 540;
  const cy = 330;
  ctx.beginPath();
  for (let i = 0; i < 6; i++) {
    const a = -Math.PI / 2 + (i * Math.PI) / 3;
    ctx[i ? 'lineTo' : 'moveTo'](cx + Math.cos(a) * 100, cy + Math.sin(a) * 100);
  }
  ctx.closePath();
  ctx.fillStyle = medal ? css(`--medal-${medal}`) || '#f2b01e' : '#d5deea';
  ctx.fill();
  ctx.lineWidth = 6;
  ctx.strokeStyle = ink;
  ctx.stroke();
  ctx.fillStyle = ink;
  ctx.font = `700 56px ${DISPLAY_FONT}`;
  ctx.fillText(medal ? MEDAL_NAME[medal] : 'No medal', 540, 500);
  ctx.font = `700 150px ${DISPLAY_FONT}`;
  ctx.fillText(runTime(sum.ride.official_ms), 540, 660);
  ctx.font = `500 36px ${DISPLAY_FONT}`;
  ctx.fillText(sum.ride.bank_name, 540, 730);
  ctx.fillStyle = '#4a5670';
  ctx.fillText(new Date(sum.ride.ended_at ?? sum.ride.started_at).toLocaleDateString('en-US', { year: 'numeric', month: 'short', day: 'numeric' }), 540, 780);
  ctx.textAlign = 'left';
  ctx.font = `600 34px ${DISPLAY_FONT}`;
  sum.run.splits.forEach((s, i) => {
    const y = 870 + i * 64;
    ctx.fillStyle = ink;
    ctx.fillText(`Split ${s.index}`, 180, y);
    ctx.textAlign = 'right';
    ctx.fillText(runTime(s.split_ms), 660, y);
    if (s.pb_delta_ms != null) {
      ctx.fillStyle = s.pb_delta_ms < 0 ? css('--delta-ahead') || '#12804f' : css('--delta-behind') || '#c4281f';
      ctx.fillText(deltaText(s.pb_delta_ms), 900, y);
    }
    ctx.textAlign = 'left';
  });
  return c;
}

export async function saveRunImage(sum: RideSummary): Promise<void> {
  const cs = getComputedStyle(document.documentElement);
  const c = drawRunCard(sum, (n) => cs.getPropertyValue(n).trim());
  const blob: Blob | null = await new Promise((r) => c.toBlob(r, 'image/png'));
  if (!blob) throw new Error('encode failed');
  const url = URL.createObjectURL(blob);
  const a = document.createElement('a');
  a.href = url;
  a.download = `gatecrash-run-${sum.ride.id}.png`;
  document.body.appendChild(a);
  a.click();
  a.remove();
  setTimeout(() => URL.revokeObjectURL(url), 2000);
}
