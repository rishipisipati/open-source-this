<script lang="ts">
  // Bottom lane strip: the 4 answers aligned with the lanes (readable at any gate distance).
  // aria-hidden: the visually hidden "Gates" list is the semantic version. Cells are clickable, not focusable.
  let { options, lane, onpick }: { options: string[]; lane: number; onpick: (i: number) => void } = $props();
  const L = ['a', 'b', 'c', 'd'];
  const sizeOf = (t: string) => (t.length <= 40 ? 's1' : t.length <= 80 ? 's2' : 's3');
</script>

<!-- svelte-ignore a11y_click_events_have_key_events -->
<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="strip" aria-hidden="true" data-testid="lane-strip">
  {#each options as o, i (i)}
    <div class="cell {sizeOf(o)}" class:cur={i === lane} style="--c:var(--lane-{L[i]});--ci:var(--lane-{L[i]}-ink)" onclick={() => onpick(i)} data-lane={i}>
      <span class="pos">{i + 1}</span>
      <span class="txt">{o}</span>
    </div>
  {/each}
</div>

<style>
  .strip {
    position: absolute; left: 50%; bottom: 12px; transform: translateX(-50%);
    width: min(1180px, calc(100vw - 48px)); min-height: var(--strip-h);
    display: grid; grid-template-columns: repeat(4, minmax(0, 1fr)); gap: 8px; z-index: 5;
  }
  .cell {
    position: relative; display: flex; align-items: center; gap: 10px; padding: 8px 12px; min-height: var(--strip-h);
    border-radius: 12px; border-top: 4px solid var(--c); cursor: pointer;
    background: color-mix(in srgb, var(--c) 18%, var(--u-hud-strong));
    color: var(--u-hud-ink); box-shadow: var(--shadow-hud); opacity: 0.85;
    transition: transform 120ms var(--ease-out-quick), opacity 120ms;
  }
  .cell.s3 { min-height: 92px; }
  .cell.cur { background: var(--c); color: var(--ci); outline: 3px solid #fff; transform: translateY(-4px); opacity: 1; }
  .pos {
    flex: none; display: grid; place-items: center; width: 20px; height: 20px; border-radius: 4px;
    border: 1.5px solid currentColor; font-size: 12px; font-weight: 700; line-height: 1;
  }
  .txt { font-weight: 600; overflow-wrap: anywhere; }
  .s1 .txt { font-size: 17px; line-height: 1.2; }
  .s2 .txt { font-size: 15px; line-height: 1.2; display: -webkit-box; -webkit-line-clamp: 2; line-clamp: 2; -webkit-box-orient: vertical; overflow: hidden; }
  .s3 .txt { font-size: 13px; line-height: 1.2; }
  @media (max-width: 700px) { .cell { padding: 6px 8px; gap: 6px; } .s1 .txt { font-size: 14px; } }
</style>
