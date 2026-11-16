class UiState {
  palette = $state(false);
  shortcuts = $state(false);
  /** Request from palette / shortcut to open "new" forms on a page. */
  intent = $state<string | null>(null);
  take(name: string) {
    if (this.intent === name) {
      this.intent = null;
      return true;
    }
    return false;
  }
}
export const ui = new UiState();
