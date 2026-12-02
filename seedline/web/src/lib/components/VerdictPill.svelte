<script lang="ts">
  import type { RuleAction } from '../api/client';
  import { ACTION_LABEL } from '../rules/fields';
  import Pill, { type Tone } from './Pill.svelte';
  let { action, dot = false }: { action: RuleAction; dot?: boolean } = $props();
  const TONE: Record<RuleAction, Tone> = { auto_approve: 'success', send_to_review: 'info', auto_reject: 'danger' };
</script>

<Pill tone={TONE[action]} {dot}>{ACTION_LABEL[action]}</Pill>
