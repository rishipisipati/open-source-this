<script lang="ts">
  import type { Severity } from '../api/types';
  import { dayHm, hours } from '../format';

  let {
    severity,
    minutes,
    at,
    label,
  }: { severity: Severity; minutes?: number | null; at?: string | null; label?: string } = $props();

  const WORD: Record<Severity, string> = { green: 'OK', amber: 'WATCH', red: 'RUNOUT' };
  const text = $derived(label ?? `${WORD[severity]} ${minutes == null ? '24 h+' : hours(minutes)}`);
  const title = $derived(at ? `Projected runout ${dayHm(at)}` : minutes == null ? 'No runout within 24 h' : undefined);
</script>

<span class="u-pill u-sev-{severity} num" {title} aria-label={title ? `${text}. ${title}` : text}>
  <i aria-hidden="true"></i>{text}
</span>
