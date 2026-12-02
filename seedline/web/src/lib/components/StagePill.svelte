<script lang="ts">
  import type { Stage } from '../api/client';
  import { humanize } from '../format';
  import Pill, { type Tone } from './Pill.svelte';
  let { stage }: { stage: Stage } = $props();
  const TONE: Record<Stage, Tone> = {
    prospect: 'neutral',
    invited: 'neutral',
    accepted: 'info',
    sample_requested: 'info',
    sample_approved: 'accent',
    shipped: 'accent',
    posted: 'success',
    selling: 'success',
    declined: 'danger',
    rejected: 'danger',
    ghosted: 'warn',
  };
</script>

<Pill tone={TONE[stage]} filled={stage === 'selling'}>{humanize(stage)}</Pill>
