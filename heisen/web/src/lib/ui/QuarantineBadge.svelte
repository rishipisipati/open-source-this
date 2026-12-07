<script lang="ts">
  import { shortDate } from '../format';
  let { state, expiresAt }: { state: 'active' | 'expiring' | 'expired'; expiresAt: string } = $props();
  const tone = $derived(state === 'expired' ? 'fail' : state === 'expiring' ? 'flaky' : 'quarantined');
  const text = $derived(
    state === 'expired' ? `expired ${shortDate(expiresAt)}` : `until ${shortDate(expiresAt)}`,
  );
</script>

<span class="badge" style="background:var(--h-{tone}-soft);color:var(--s-{tone})">
  <span class="hatch" aria-hidden="true"></span><span class="sr-only">quarantined,</span>{text}
</span>

<style>
  .hatch {
    width: 9px;
    height: 9px;
    border-radius: 2px;
    background-image: repeating-linear-gradient(45deg, currentColor 0 1.5px, transparent 1.5px 3px);
    box-shadow: inset 0 0 0 1px currentColor;
  }
</style>
