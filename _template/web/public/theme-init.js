// Runs before first paint (see index.html). Keep the key in sync with src/lib/stores/theme.svelte.ts.
try {
  var t = localStorage.getItem('__APP_SLUG__.theme');
  if (t === 'light' || t === 'dark') document.documentElement.dataset.theme = t;
} catch {
  /* storage blocked: system theme */
}
