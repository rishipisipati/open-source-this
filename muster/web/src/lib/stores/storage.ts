/** localStorage for per-viewer UI conveniences only. Every access is guarded. */
export function load<T>(key: string, fallback: T): T {
  try {
    const raw = localStorage.getItem(`muster.${key}`);
    return raw === null ? fallback : (JSON.parse(raw) as T);
  } catch {
    return fallback;
  }
}
export function save(key: string, value: unknown) {
  try {
    localStorage.setItem(`muster.${key}`, JSON.stringify(value));
  } catch {
    /* storage unavailable: preference lives for this tab only */
  }
}
