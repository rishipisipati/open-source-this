// Bank import requests: the file goes up as-is (text/csv or application/json); the server validates.
import { api, unwrap } from '../api/client';
import type { Bank, ImportValidation } from '../api/types';

const base = (import.meta.env.VITE_API_BASE ?? '').replace(/\/$/, '');
export const SAMPLE_CSV_URL = `${base}/api/banks/sample.csv`;

export interface PickedFile {
  name: string;
  text: string;
  type: 'text/csv' | 'application/json';
  rows: number;
}

export async function readFile(f: File): Promise<PickedFile> {
  const text = await f.text();
  const json = /\.json$/i.test(f.name) || f.type.includes('json') || /^\s*[[{]/.test(text);
  const rows = json ? 0 : Math.max(0, text.split(/\r?\n/).filter((l) => l.trim()).length - 1);
  return { name: f.name, text, type: json ? 'application/json' : 'text/csv', rows };
}

export function validate(f: PickedFile): Promise<ImportValidation> {
  return unwrap(
    api.POST('/api/banks/validate', {
      body: f.text as never,
      bodySerializer: (b: unknown) => b as string,
      headers: { 'Content-Type': f.type },
    }),
  );
}

export function commit(f: PickedFile, name: string): Promise<Bank> {
  return unwrap(
    api.POST('/api/banks', {
      params: { query: { name } },
      body: f.text as never,
      bodySerializer: (b: unknown) => b as string,
      headers: { 'Content-Type': f.type },
    }),
  );
}

export function bankNameFrom(file: string): string {
  const n = file.replace(/\.(csv|json)$/i, '').replace(/[_-]+/g, ' ').trim();
  return (n.charAt(0).toUpperCase() + n.slice(1)).slice(0, 80) || 'New bank';
}
