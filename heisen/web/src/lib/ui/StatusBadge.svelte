<script lang="ts">
  type Status =
    'healthy' | 'flaky' | 'broken' | 'quarantined' | 'pass' | 'fail' | 'pass_on_retry' | 'skipped';
  let { status }: { status: Status } = $props();
  const MAP: Record<Status, { glyph: string; label: string; tone: string }> = {
    healthy: { glyph: '●', label: 'healthy', tone: 'pass' },
    pass: { glyph: '●', label: 'pass', tone: 'pass' },
    flaky: { glyph: '◐', label: 'flaky', tone: 'flaky' },
    pass_on_retry: { glyph: '◐', label: 'pass on retry', tone: 'flaky' },
    fail: { glyph: '■', label: 'fail', tone: 'fail' },
    broken: { glyph: '✕', label: 'broken', tone: 'broken' },
    quarantined: { glyph: '▨', label: 'quarantined', tone: 'quarantined' },
    skipped: { glyph: '○', label: 'skipped', tone: 'skipped' },
  };
  const m = $derived(MAP[status]);
</script>

<span class="badge" style="background:var(--h-{m.tone}-soft);color:var(--s-{m.tone})">
  <span aria-hidden="true">{m.glyph}</span>{m.label}
</span>
