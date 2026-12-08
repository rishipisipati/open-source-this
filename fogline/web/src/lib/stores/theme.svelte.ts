export type Theme = 'dark' | 'light' | 'system';
const KEY = 'fogline-theme';

function read(): Theme {
  try {
    const v = localStorage.getItem(KEY);
    if (v === 'dark' || v === 'light' || v === 'system') return v;
  } catch {
    /* storage blocked */
  }
  // Follow the OS; tokens.css is dark unless the OS prefers light.
  return 'system';
}

class ThemeStore {
  value = $state<Theme>(read());
  set(t: Theme) {
    this.value = t;
    try {
      localStorage.setItem(KEY, t);
    } catch {
      /* storage blocked */
    }
    apply(t);
  }
  cycle() {
    this.set(this.value === 'dark' ? 'light' : this.value === 'light' ? 'system' : 'dark');
  }
}

export function apply(t: Theme) {
  const el = document.documentElement;
  if (t === 'system') el.removeAttribute('data-theme');
  else el.setAttribute('data-theme', t);
}

export const theme = new ThemeStore();
apply(theme.value);
