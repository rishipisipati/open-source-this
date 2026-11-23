export type ThemeChoice = 'light' | 'dark' | 'system';
const KEY = 'coffer-theme';

function read(): ThemeChoice {
  try {
    const v = localStorage.getItem(KEY);
    return v === 'light' || v === 'dark' ? v : 'system';
  } catch {
    return 'system';
  }
}

class Theme {
  choice = $state<ThemeChoice>(typeof window === 'undefined' ? 'system' : read());

  set(next: ThemeChoice): void {
    this.choice = next;
    const el = document.documentElement;
    el.classList.remove('light', 'dark');
    if (next !== 'system') el.classList.add(next);
    try {
      if (next === 'system') localStorage.removeItem(KEY);
      else localStorage.setItem(KEY, next);
    } catch {
      /* storage unavailable: choice lasts for this page only */
    }
  }

  cycle(): void {
    this.set(this.choice === 'light' ? 'dark' : this.choice === 'dark' ? 'system' : 'light');
  }
}

export const theme = new Theme();
