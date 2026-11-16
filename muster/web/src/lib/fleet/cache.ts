import { api, call, type Schemas } from '../api/client';

type Win = '1h' | '6h' | '24h';
const TTL = 30_000;
const samples = new Map<string, { at: number; p: Promise<Schemas['SampleSeries']> }>();
const details = new Map<string, { at: number; p: Promise<Schemas['DeviceDetail']> }>();

export function getSamples(id: string, window: Win, points: number, fresh = false) {
  const k = `${id}|${window}|${points}`;
  const hit = samples.get(k);
  if (!fresh && hit && Date.now() - hit.at < TTL) return hit.p;
  const p = call(api.GET('/api/devices/{device_id}/samples', { params: { path: { device_id: id }, query: { window, points } } }));
  samples.set(k, { at: Date.now(), p });
  p.catch(() => samples.delete(k));
  return p;
}

export function getDetail(id: string, fresh = false) {
  const hit = details.get(id);
  if (!fresh && hit && Date.now() - hit.at < TTL) return hit.p;
  const p = call(api.GET('/api/devices/{device_id}', { params: { path: { device_id: id } } }));
  details.set(id, { at: Date.now(), p });
  p.catch(() => details.delete(id));
  return p;
}

export function thresholdFor(s: Schemas['SampleSeries'] | null, metric: Schemas['Metric']): number | null {
  return s?.thresholds.find((t) => t.metric === metric)?.threshold ?? null;
}
