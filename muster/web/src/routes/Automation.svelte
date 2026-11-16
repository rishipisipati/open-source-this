<script lang="ts">
  import Tabs from '../lib/components/Tabs.svelte';
  import TopBar from '../lib/components/TopBar.svelte';
  import Monitors from '../lib/automation/Monitors.svelte';
  import Runs from '../lib/automation/Runs.svelte';
  import Scripts from '../lib/automation/Scripts.svelte';
  import { router } from '../lib/router.svelte';

  type Tab = 'scripts' | 'runs' | 'monitors';
  let { tab }: { tab: Tab } = $props();
  const tabs: { value: Tab; label: string }[] = [
    { value: 'scripts', label: 'Scripts' },
    { value: 'runs', label: 'Runs' },
    { value: 'monitors', label: 'Monitors' }
  ];
</script>

<TopBar title="Automation" />
<main class="page">
  <div class="inner">
    <Tabs label="Automation sections" {tabs} value={tab} onchange={(v) => router.navigate(`/automation/${v}`)} />
    <div class="body" id="panel-{tab}" role="tabpanel" aria-labelledby="tab-{tab}">
      {#if tab === 'scripts'}<Scripts />{:else if tab === 'runs'}<Runs />{:else}<Monitors />{/if}
    </div>
  </div>
</main>

<style>
  .page { flex: 1; min-height: 0; overflow: auto; }
  .inner { max-width: 1280px; margin: 0 auto; padding: 12px 20px 20px; display: flex; flex-direction: column; gap: 16px; height: 100%; box-sizing: border-box; min-height: 560px; }
  .body { flex: 1; min-height: 0; display: flex; flex-direction: column; }
</style>
