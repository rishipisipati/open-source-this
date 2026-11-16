export type ThemePref = 'system' | 'light' | 'dark';
const KEY = 'lintel-theme';

function read(): ThemePref {
  try {
    const v = localStorage.getItem(KEY);
    if (v === 'light' || v === 'dark') return v;
  } catch {
    /* storage unavailable */
  }
  return 'system';
}

class Theme {
  pref = $state<ThemePref>(read());
  set(p: ThemePref) {
    this.pref = p;
    try {
      if (p === 'system') localStorage.removeItem(KEY);
      else localStorage.setItem(KEY, p);
    } catch {
      /* ignore */
    }
    if (p === 'system') delete document.documentElement.dataset.theme;
    else document.documentElement.dataset.theme = p;
  }
  cycle() {
    this.set(this.pref === 'system' ? 'light' : this.pref === 'light' ? 'dark' : 'system');
  }
}
export const theme = new Theme();
