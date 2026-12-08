<script lang="ts">
  import type { S } from '../api/client';
  import { ageMs } from '../format';

  let { conn, connecting = false }: { conn: S['Connection'] | null; connecting?: boolean } = $props();

  const view = $derived.by(() => {
    if (connecting && !conn) return { tone: 'text-fg bg-surface-2', dot: 'bg-faint', text: 'Connecting…' };
    if (!conn || conn.state === 'not_connected' || conn.last_packet_age_ms === null)
      return { tone: 'text-fg bg-surface-2', dot: 'bg-faint', text: 'Not connected' };
    if (conn.state === 'receiving')
      return { tone: 'text-fg bg-good-bg', dot: 'bg-good', text: `Receiving, ${ageMs(conn.last_packet_age_ms)} ago` };
    return { tone: 'text-fg bg-warn-bg', dot: 'bg-warn', text: `No packets for ${ageMs(conn.last_packet_age_ms)}` };
  });
</script>

<span class="num inline-flex h-7 items-center gap-2 rounded-full px-3 text-xs font-medium {view.tone}">
  <span class="size-2 rounded-full {view.dot}" aria-hidden="true"></span>{view.text}
</span>
