<script lang="ts" module>
  export type Tone = 'ok' | 'warn' | 'crit' | 'offline' | 'info' | 'neutral' | 'accent';
  const MAP: Record<string, { tone: Tone; label: string; outline?: boolean }> = {
    critical: { tone: 'crit', label: 'Critical' },
    warning: { tone: 'warn', label: 'Warning' },
    info: { tone: 'info', label: 'Info' },
    online: { tone: 'ok', label: 'Online' },
    degraded: { tone: 'warn', label: 'Degraded' },
    offline: { tone: 'offline', label: 'Offline' },
    open: { tone: 'crit', label: 'Open', outline: true },
    acknowledged: { tone: 'warn', label: 'Acknowledged' },
    resolved: { tone: 'ok', label: 'Resolved' },
    queued: { tone: 'neutral', label: 'Queued' },
    running: { tone: 'info', label: 'Running' },
    succeeded: { tone: 'ok', label: 'Succeeded' },
    failed: { tone: 'crit', label: 'Failed' },
    draft: { tone: 'neutral', label: 'Draft' },
    paused: { tone: 'warn', label: 'Paused' },
    halted: { tone: 'crit', label: 'Halted' },
    completed: { tone: 'ok', label: 'Completed' },
    cancelled: { tone: 'offline', label: 'Cancelled' },
    available: { tone: 'neutral', label: 'Available' },
    in_rollout: { tone: 'info', label: 'In rollout' },
    deployed: { tone: 'ok', label: 'Deployed' },
    important: { tone: 'warn', label: 'Important' },
    moderate: { tone: 'info', label: 'Moderate' },
    low: { tone: 'neutral', label: 'Low' },
    waiting: { tone: 'neutral', label: 'Waiting' }
  };
  export function badgeFor(k: string) {
    return MAP[k] ?? { tone: 'neutral' as Tone, label: k };
  }
</script>

<script lang="ts">
  let { kind, label, tone, outline }: { kind?: string; label?: string; tone?: Tone; outline?: boolean } = $props();
  const conf = $derived(kind ? badgeFor(kind) : { tone: tone ?? 'neutral', label: label ?? '', outline: false });
</script>

<span class="badge t-{tone ?? conf.tone}" class:outline={outline ?? conf.outline}>
  <span class="dot" aria-hidden="true"></span>{label ?? conf.label}
</span>

<style>
  .badge {
    display: inline-flex; align-items: center; gap: 5px; height: 20px; padding: 0 8px; border-radius: var(--radius-pill);
    font-size: var(--text-xs); font-weight: 500; white-space: nowrap; line-height: 1; flex-shrink: 0;
  }
  .dot { width: 6px; height: 6px; border-radius: 50%; background: currentColor; }
  .t-ok { background: var(--ok-soft); color: var(--ok-fg); }
  .t-warn { background: var(--warn-soft); color: var(--warn-fg); }
  .t-crit { background: var(--crit-soft); color: var(--crit-fg); }
  .t-offline { background: var(--offline-soft); color: var(--offline-fg); }
  .t-offline .dot { background: transparent; border: 1.5px solid currentColor; width: 7px; height: 7px; }
  .t-info, .t-accent { background: var(--info-soft); color: var(--info-fg); }
  .t-neutral { background: var(--surface-3); color: var(--fg-muted); }
  .t-neutral .dot { border-radius: 1px; }
  .t-warn .dot { border-radius: 1px; transform: rotate(45deg); width: 5.5px; height: 5.5px; }
  .outline { background: transparent; box-shadow: inset 0 0 0 1px currentColor; }
</style>
