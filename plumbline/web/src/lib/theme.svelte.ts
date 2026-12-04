export type ThemeMode = 'system' | 'light' | 'dark';
const KEY = 'pl-theme';

function read(): ThemeMode {
  try {
    const v = localStorage.getItem(KEY);
    return v === 'light' || v === 'dark' ? v : 'system';
  } catch {
    return 'system';
  }
}

class Theme {
  mode = $state<ThemeMode>(read());
  set(m: ThemeMode) {
    this.mode = m;
    const el = document.documentElement;
    el.classList.remove('light', 'dark');
    if (m !== 'system') el.classList.add(m);
    try {
      if (m === 'system') localStorage.removeItem(KEY);
      else localStorage.setItem(KEY, m);
    } catch {
      /* storage blocked: theme still applies for this page */
    }
  }
  cycle() {
    this.set(this.mode === 'system' ? 'light' : this.mode === 'light' ? 'dark' : 'system');
  }
}
export const theme = new Theme();
