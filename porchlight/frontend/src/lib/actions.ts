import { store } from './store.svelte';
import { ui } from './ui.svelte';
import type { Reservation } from './types';

/** Delete a stay, offering a one-tap undo that recreates it. */
export async function removeWithUndo(r: Reservation) {
  try {
    await store.remove(r.id);
    if (ui.selected === r.id) ui.selected = null;
    const { id: _id, external_uid: _x, ...rest } = r;
    store.toast('info', `Deleted ${r.guest_name || 'owner block'}`, {
      label: 'Undo',
      run: () =>
        store
          .create(rest)
          .then(() => store.toast('ok', 'Restored'))
          .catch(() => store.toast('error', 'Could not restore — the dates were taken')),
    });
  } catch {
    store.toast('error', 'Delete failed');
  }
}
