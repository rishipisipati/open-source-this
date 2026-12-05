// Per-screen document title override (e.g. the open graph's title). App.svelte reads it.
class Page {
  title = $state<string | null>(null);
}
export const page = new Page();
