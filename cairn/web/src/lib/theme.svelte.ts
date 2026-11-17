export type ThemeMode = 'light' | 'dark' | 'system';

function read(): ThemeMode {
  try {
    const v = localStorage.getItem('cairn-theme');
    return v === 'light' || v === 'dark' ? v : 'system';
  } catch {
    return 'system';
  }
}

class Theme {
  mode = $state<ThemeMode>(read());
  set(mode: ThemeMode): void {
    this.mode = mode;
    const root = document.documentElement;
    root.classList.remove('light', 'dark');
    if (mode !== 'system') root.classList.add(mode);
    try {
      if (mode === 'system') localStorage.removeItem('cairn-theme');
      else localStorage.setItem('cairn-theme', mode);
    } catch {
      /* storage unavailable */
    }
  }
}
export const theme = new Theme();
