<script lang="ts">
  import Icon from './Icon.svelte';
  import { cap } from '../util';
  type O = 'allow' | 'mfa' | 'deny';
  let {
    outcome,
    factor = null,
    frequency = null,
    hours = null,
    detail = true,
    size = 'sm',
    class: cls = '',
  }: { outcome: O; factor?: string | null; frequency?: string | null; hours?: number | null; detail?: boolean; size?: 'sm' | 'lg'; class?: string } = $props();
  const C: Record<O, string> = { allow: 'bg-allow-bg text-allow', mfa: 'bg-mfa-bg text-mfa', deny: 'bg-deny-bg text-deny' };
  const text = $derived.by(() => {
    if (outcome !== 'mfa') return cap(outcome);
    let t = 'MFA';
    if (detail && factor) t += ` · ${factor === 'any' ? 'any factor' : factor}`;
    if (detail && frequency) t += frequency === 'hours' ? ` every ${hours} hours` : ' every sign-in';
    return t;
  });
</script>

<span
  class="inline-flex max-w-full items-center gap-1 whitespace-nowrap rounded-sm font-semibold {C[outcome]}
    {size === 'lg' ? 'h-8 px-3 text-lg' : 'h-5 px-1.5 text-2xs'} {cls}"
>
  <Icon name={outcome === 'allow' ? 'check' : outcome === 'mfa' ? 'mfa' : 'deny'} size={size === 'lg' ? 16 : 11} />
  <span class="truncate">{text}</span>
</span>
