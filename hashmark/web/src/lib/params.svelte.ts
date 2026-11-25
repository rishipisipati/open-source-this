import { router } from './router.svelte';

/** Numeric id segment of the current path (/sessions/:id/..., /playlists/:id), 0 when absent. */
export function routeId(): number {
  const m = /^\/(?:sessions|playlists)\/(\d+)/.exec(router.path);
  return m ? Number(m[1]) : 0;
}
