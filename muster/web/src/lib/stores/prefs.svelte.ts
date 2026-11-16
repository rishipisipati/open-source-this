import { load, save } from './storage';

export type ThemePref = 'light' | 'dark' | 'system';
export type Density = 'compact' | 'comfortable' | 'large';

function readTheme(): ThemePref {
  try {
    const t = localStorage.getItem('muster.theme');
    return t === 'light' || t === 'dark' ? t : 'system';
  } catch {
    return 'system';
  }
}

class Prefs {
  theme = $state<ThemePref>(readTheme());
  density = $state<Density>(load<Density>('density', 'comfortable'));
  sidebarCollapsed = $state<boolean>(load('sidebar', false));
  recentDevices = $state<{ id: string; hostname: string; client: string }[]>(load('recent', []));
  reducedMotion = $state(false);

  constructor() {
    if (typeof window !== 'undefined') {
      const mq = window.matchMedia('(prefers-reduced-motion: reduce)');
      this.reducedMotion = mq.matches;
      mq.addEventListener('change', (e) => (this.reducedMotion = e.matches));
    }
  }

  setTheme(t: ThemePref) {
    this.theme = t;
    const root = document.documentElement;
    if (t === 'system') delete root.dataset.theme;
    else root.dataset.theme = t;
    try {
      if (t === 'system') localStorage.removeItem('muster.theme');
      else localStorage.setItem('muster.theme', t);
    } catch {
      /* ignore */
    }
  }
  cycleTheme() {
    const dark = this.theme === 'dark' || (this.theme === 'system' && matchMedia('(prefers-color-scheme: dark)').matches);
    this.setTheme(dark ? 'light' : 'dark');
  }
  setDensity(d: Density) {
    this.density = d;
    save('density', d);
  }
  toggleSidebar() {
    this.sidebarCollapsed = !this.sidebarCollapsed;
    save('sidebar', this.sidebarCollapsed);
  }
  pushRecent(d: { id: string; hostname: string; client: string }) {
    this.recentDevices = [d, ...this.recentDevices.filter((r) => r.id !== d.id)].slice(0, 6);
    save('recent', this.recentDevices);
  }
}

export const prefs = new Prefs();
