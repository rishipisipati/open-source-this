export type ThemeMode = 'system' | 'light' | 'dark';
const KEY = '__APP_SLUG__.theme';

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
    const root = document.documentElement;
    if (m === 'system') delete root.dataset.theme;
    else root.dataset.theme = m;
    try {
      if (m === 'system') localStorage.removeItem(KEY);
      else localStorage.setItem(KEY, m);
    } catch {
      /* storage unavailable: theme still applies for this page */
    }
  }
  cycle() {
    this.set(this.mode === 'system' ? 'light' : this.mode === 'light' ? 'dark' : 'system');
  }
}
export const theme = new Theme();
