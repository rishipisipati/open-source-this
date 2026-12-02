import { api, call, ApiError } from './api/client';
import { toast } from './stores/toast.svelte';
import { refreshMe } from './stores/session.svelte';
import { plural } from './format';

/** POST /sim/advance and announce the result. Returns true when the world moved. */
export async function advanceSimulator(days = 1): Promise<boolean> {
  try {
    const r = await call(api.POST('/api/v1/sim/advance', { body: { days } }));
    toast(`Advanced to day ${r.sim_day}. ${plural(r.new_requests, 'new request')}, ${plural(r.new_orders, 'order')}.`);
    await refreshMe();
    return true;
  } catch (e) {
    const msg =
      e instanceof ApiError && e.status === 409
        ? 'The simulator is already advancing. Try again in a moment.'
        : `Couldn't advance the simulator. ${e instanceof Error ? e.message : ''}`.trim();
    toast(msg, 'error');
    return false;
  }
}
