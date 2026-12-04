<script lang="ts">
  import StatusChip from './StatusChip.svelte';
  import { statusLabel } from '../format';
  let { status }: { status: string } = $props();
  const map: Record<string, { tone: 'neutral' | 'info' | 'success' | 'muted' | 'warning'; icon: string }> = {
    draft: { tone: 'neutral', icon: 'edit' },
    in_review: { tone: 'info', icon: 'eye' },
    approved: { tone: 'success', icon: 'check' },
    retired: { tone: 'muted', icon: 'minus' },
    not_started: { tone: 'neutral', icon: 'minus' },
    in_progress: { tone: 'warning', icon: 'clock' },
    submitted: { tone: 'success', icon: 'check' },
  };
  const m = $derived(map[status] ?? map.draft);
</script>

<StatusChip tone={m.tone} icon={m.icon}>{statusLabel(status)}</StatusChip>
