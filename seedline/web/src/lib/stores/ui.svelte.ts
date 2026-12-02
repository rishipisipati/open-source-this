// Cross-screen UI state: creator drawer, shortcut sheet, live announcements.
export const ui = $state<{
  creatorId: number | null;
  creatorList: number[];
  returnFocus: HTMLElement | null;
  shortcutsOpen: boolean;
  announcement: string;
}>({ creatorId: null, creatorList: [], returnFocus: null, shortcutsOpen: false, announcement: '' });

export function openCreator(id: number, list: number[] = []): void {
  ui.returnFocus = document.activeElement instanceof HTMLElement ? document.activeElement : null;
  ui.creatorList = list;
  ui.creatorId = id;
}

export function closeCreator(): void {
  ui.creatorId = null;
  const el = ui.returnFocus;
  ui.returnFocus = null;
  queueMicrotask(() => el?.focus());
}

/** Polite screen-reader announcement (global live region). */
export function announce(text: string): void {
  ui.announcement = '';
  queueMicrotask(() => (ui.announcement = text));
}
