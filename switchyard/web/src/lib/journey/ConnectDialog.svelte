<script lang="ts">
  // Keyboard way to connect: choose an output of the step, then the target step (or none).
  import type { Port } from '../api/types';
  import Button from '../components/Button.svelte';
  import Modal from '../components/Modal.svelte';
  import Select from '../components/Select.svelte';
  import type { Editor } from './editor.svelte';
  import { META, connectProblem, portLabel } from './graph';

  let { ed, nodeId, initialPort = null, onclose, onstatus }: { ed: Editor; nodeId: string | null; initialPort?: Port | null; onclose: () => void; onstatus: (m: string) => void } = $props();

  const node = $derived(nodeId ? ed.node(nodeId) : undefined);
  let port = $state('');
  let target = $state('');
  $effect(() => {
    const n = node;
    if (!n) return;
    const p = initialPort ?? META[n.type].ports[0] ?? 'out';
    port = p;
  });
  $effect(() => {
    const n = node;
    if (!n || !port) return;
    target = ed.graph.edges.find((e) => e.from === n.id && e.port === port)?.to ?? '';
  });
  const problem = $derived(node && target ? connectProblem(ed.graph, node.id, target) : null);

  function save() {
    if (!node) return;
    const p = port as Port;
    if (!target) {
      ed.disconnect(node.id, p);
      onstatus(`Disconnected ${node.title} (${p}).`);
      onclose();
      return;
    }
    const err = ed.tryConnect(node.id, p, target);
    onstatus(err ?? `Connected ${node.title} (${p}) to ${ed.node(target)?.title}.`);
    if (!err) onclose();
  }
</script>

<Modal open={node != null} title={node ? `Connect ${node.title}` : 'Connect'} {onclose}>
  {#if node}
    {#if META[node.type].ports.length === 0}
      <p class="text-ink-2">Exit steps have no outputs.</p>
    {:else}
      <div class="flex flex-col gap-3">
        <Select label="Output" bind:value={port} options={META[node.type].ports.map((p) => ({ value: p, label: portLabel(node, p) || p }))} />
        <Select
          label="Next step"
          bind:value={target}
          options={[{ value: '', label: 'Not connected' }, ...ed.graph.nodes.filter((n) => n.id !== node.id && n.type !== 'entry').map((n) => ({ value: n.id, label: `${n.title} (${META[n.type].label})` }))]}
        />
        {#if problem}<p class="text-sm text-danger-ink" role="alert">{problem}</p>{/if}
      </div>
    {/if}
  {/if}
  {#snippet footer()}
    <Button onclick={onclose}>Cancel</Button>
    <Button variant="primary" disabled={!!problem || !node || META[node.type].ports.length === 0} onclick={save}>{target ? 'Connect' : 'Disconnect'}</Button>
  {/snippet}
</Modal>
