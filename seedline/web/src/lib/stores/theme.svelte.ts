export type ThemePref = 'light' | 'dark' | 'system';
const KEY = 'seedline.theme';

function read(): ThemePref {
  try {
    const v = localStorage.getItem(KEY);
    return v === 'light' || v === 'dark' ? v : 'system';
  } catch {
    return 'system';
  }
}

export const theme = $state({ pref: read() });

function apply(): void {
  const dark =
    theme.pref === 'dark' || (theme.pref === 'system' && window.matchMedia('(prefers-color-scheme: dark)').matches);
  const root = document.documentElement;
  root.classList.remove('light', 'dark');
  root.classList.add(dark ? 'dark' : 'light');
  root.setAttribute('data-theme', dark ? 'dark' : 'light');
}

export function setTheme(pref: ThemePref): void {
  theme.pref = pref;
  try {
    localStorage.setItem(KEY, pref);
  } catch {
    /* storage blocked: theme still applies for this page */
  }
  apply();
}

window.matchMedia('(prefers-color-scheme: dark)').addEventListener('change', () => {
  if (theme.pref === 'system') apply();
});
