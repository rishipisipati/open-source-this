import { api, unwrap, errorMessage } from './api/client';
import type { Grant, Role } from './api/types';
import { toasts } from './toast.svelte';
import { roleName } from './format';

export function itemName(path: string): string {
  const parts = path.split('/').filter(Boolean);
  return parts[parts.length - 1] ?? path;
}

/** POST /grants with the preview's policy version, then toast with Undo (DELETE /grants/{id}). */
export async function commitGrant(args: {
  principalId: string;
  itemId: string;
  role: Role;
  policyVersion: number;
  onUndone?: () => void;
}): Promise<Grant> {
  const g = await unwrap(
    api.POST('/grants', {
      body: { principal_id: args.principalId, item_id: args.itemId, role: args.role, if_policy_version: args.policyVersion },
    }),
  );
  toasts.show(`Granted ${roleName(g.role)} on ${itemName(g.item.path)} to ${g.principal.name}`, {
    action: {
      label: 'Undo',
      run: async () => {
        try {
          await unwrap(api.DELETE('/grants/{grant_id}', { params: { path: { grant_id: g.id } } }));
          toasts.show(`Removed ${roleName(g.role)} on ${itemName(g.item.path)} from ${g.principal.name}`);
          args.onUndone?.();
        } catch (e) {
          toasts.error(`Couldn't undo the grant. ${errorMessage(e)}`);
        }
      },
    },
  });
  return g;
}
