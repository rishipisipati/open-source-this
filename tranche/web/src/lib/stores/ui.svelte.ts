/** Global UI state: theme, toasts, overlays, density, announcements. */

/* ------------------------------------------------------------------ theme */
export type ThemePref = 'system' | 'light' | 'dark';
const THEME_KEY = 'tranche.theme';

function readTheme(): ThemePref {
  try {
    const t = localStorage.getItem(THEME_KEY);
    return t === 'light' || t === 'dark' ? t : 'system';
  } catch {
    return 'system';
  }
}

class Theme {
  pref = $state<ThemePref>(typeof localStorage !== 'undefined' ? readTheme() : 'system');
  systemDark = $state(typeof matchMedia !== 'undefined' ? matchMedia('(prefers-color-scheme: dark)').matches : false);
  resolved = $derived<'light' | 'dark'>(this.pref === 'system' ? (this.systemDark ? 'dark' : 'light') : this.pref);

  constructor() {
    if (typeof matchMedia !== 'undefined') {
      matchMedia('(prefers-color-scheme: dark)').addEventListener('change', (e) => (this.systemDark = e.matches));
    }
  }

  set(p: ThemePref): void {
    this.pref = p;
    try {
      if (p === 'system') localStorage.removeItem(THEME_KEY);
      else localStorage.setItem(THEME_KEY, p);
    } catch {
      /* storage unavailable: theme still applies for this session */
    }
    if (p === 'system') document.documentElement.removeAttribute('data-theme');
    else document.documentElement.setAttribute('data-theme', p);
  }

  /** System → Light → Dark → System. */
  cycle(): ThemePref {
    const next: ThemePref = this.pref === 'system' ? 'light' : this.pref === 'light' ? 'dark' : 'system';
    this.set(next);
    return next;
  }

  label(p: ThemePref = this.pref): string {
    return p === 'system' ? 'System' : p === 'light' ? 'Light' : 'Dark';
  }
  nextLabel(): string {
    return this.label(this.pref === 'system' ? 'light' : this.pref === 'light' ? 'dark' : 'system');
  }
}
export const theme = new Theme();

/* ------------------------------------------------------------------ toasts */
export type ToastTone = 'success' | 'info' | 'warning' | 'error';
export interface ToastAction {
  label: string;
  run: () => void;
}
export interface Toast {
  id: number;
  tone: ToastTone;
  message: string;
  actions: ToastAction[];
  /** ms; 0 = sticky. */
  timeout: number;
}

class Toasts {
  items = $state<Toast[]>([]);
  private seq = 0;

  push(message: string, opts: { tone?: ToastTone; actions?: ToastAction[]; timeout?: number } = {}): number {
    const tone = opts.tone ?? 'success';
    const id = ++this.seq;
    const t: Toast = { id, tone, message, actions: opts.actions ?? [], timeout: opts.timeout ?? (tone === 'error' ? 0 : 5000) };
    this.items = [...this.items, t].slice(-3);
    return id;
  }
  success(message: string, actions?: ToastAction[]): number {
    return this.push(message, { tone: 'success', actions });
  }
  info(message: string, actions?: ToastAction[]): number {
    return this.push(message, { tone: 'info', actions });
  }
  error(message: string, actions?: ToastAction[]): number {
    return this.push(message, { tone: 'error', actions });
  }
  dismiss(id: number): void {
    this.items = this.items.filter((t) => t.id !== id);
  }
}
export const toasts = new Toasts();

/* ------------------------------------------------------------------ overlays */
class Overlays {
  palette = $state(false);
  paletteInitial = $state<string>('');
  shortcuts = $state(false);
  companySwitcher = $state(false);
  navCollapsed = $state(false);
  mobileNav = $state(false);
  /** Element focused before an overlay opened (restored on close). */
  returnFocus: HTMLElement | null = null;

  openPalette(initial = ''): void {
    this.returnFocus = document.activeElement as HTMLElement | null;
    this.paletteInitial = initial;
    this.palette = true;
  }
  closePalette(): void {
    this.palette = false;
    const el = this.returnFocus;
    this.returnFocus = null;
    queueMicrotask(() => el?.focus?.());
  }
}
export const overlays = new Overlays();

/* ------------------------------------------------------------------ density */
const DENSITY_KEY = 'tranche.density';
class Density {
  compact = $state(false);
  constructor() {
    try {
      this.compact = localStorage.getItem(DENSITY_KEY) === 'compact';
    } catch {
      /* default */
    }
  }
  toggle(): void {
    this.compact = !this.compact;
    try {
      localStorage.setItem(DENSITY_KEY, this.compact ? 'compact' : 'comfortable');
    } catch {
      /* ignore */
    }
  }
}
export const density = new Density();

/* ------------------------------------------------------------------ live regions */
class Announcer {
  polite = $state('');
  route = $state('');
  say(msg: string): void {
    this.polite = '';
    queueMicrotask(() => (this.polite = msg));
  }
  sayRoute(msg: string): void {
    this.route = '';
    queueMicrotask(() => (this.route = msg));
  }
}
export const announcer = new Announcer();

/** Shared "now" so pages agree on today's date. */
export const clock = { today: new Date() };
