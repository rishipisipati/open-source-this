<script lang="ts" module>
  export interface AppFormValue {
    display_name: string;
    redirect_uris: string;
    policy_id: string;
    groups: { id: string; label: string }[];
  }
  export function validRedirect(u: string) {
    return /^https:\/\/[^\s]+$/.test(u) || /^http:\/\/(localhost|127\.0\.0\.1)(:\d+)?(\/[^\s]*)?$/.test(u);
  }
  export function parseUris(s: string) {
    return s.split('\n').map((x) => x.trim()).filter(Boolean);
  }
</script>

<script lang="ts">
  import Input from '../lib/ui/Input.svelte';
  import Textarea from '../lib/ui/Textarea.svelte';
  import Select from '../lib/ui/Select.svelte';
  import Combobox from '../lib/ui/Combobox.svelte';
  import { refs } from '../lib/stores/refs.svelte';

  let { value = $bindable(), errors = {}, formId, onsubmit }: { value: AppFormValue; errors?: Record<string, string | null>; formId: string; onsubmit: (e: SubmitEvent) => void } = $props();
  const groupItems = $derived(refs.groups.map((g) => ({ id: g.id, label: g.name, secondary: `${g.member_count} members` })));
</script>

<form id={formId} class="space-y-4" onsubmit={onsubmit} novalidate>
  <Input id="{formId}-name" label="Name" bind:value={value.display_name} error={errors.display_name} maxlength={80} required />
  <Textarea id="{formId}-uris" label="Redirect URIs" help="One per line. Exact match at sign-in." bind:value={value.redirect_uris} error={errors.redirect_uris} placeholder="https://app.example.com/oidc/callback" />
  <Select id="{formId}-policy" label="Policy" bind:value={value.policy_id} error={errors.policy_id} options={refs.policies.map((p) => ({ value: p.id, label: p.name }))} />
  <Combobox id="{formId}-groups" label="Assigned groups" multiple source={groupItems} bind:selected={value.groups} placeholder="Add a group" />
</form>
