export type ThemePref = 'system' | 'light' | 'dark';
const KEY = 'heisen-theme';

function read(): ThemePref {
  try {
    const v = localStorage.getItem(KEY);
    return v === 'light' || v === 'dark' ? v : 'system';
  } catch {
    return 'system';
  }
}

class Theme {
  pref = $state<ThemePref>(read());

  set(p: ThemePref): void {
    this.pref = p;
    const el = document.documentElement;
    el.classList.remove('light', 'dark');
    if (p !== 'system') el.classList.add(p);
    try {
      if (p === 'system') localStorage.removeItem(KEY);
      else localStorage.setItem(KEY, p);
    } catch {
      /* storage blocked */
    }
  }

  get effective(): 'light' | 'dark' {
    if (this.pref !== 'system') return this.pref;
    return matchMedia('(prefers-color-scheme: dark)').matches ? 'dark' : 'light';
  }

  toggle(): void {
    this.set(this.effective === 'dark' ? 'light' : 'dark');
  }
}

export const theme = new Theme();
