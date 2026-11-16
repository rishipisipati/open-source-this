/** Global overlays that any screen (or the palette) can open. */
class UI {
  paletteOpen = $state(false);
  shortcutsOpen = $state(false);
  run = $state<{ deviceIds?: string[] | null; scriptId?: string | null } | null>(null);

  openRun(opts: { deviceIds?: string[] | null; scriptId?: string | null }) {
    this.run = opts;
  }
}
export const ui = new UI();
