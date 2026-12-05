<script lang="ts">
  import type { Table } from '../../api/types';
  // Editable data table (columns x1, y1, ...). Cells are plain numbers; empty = null.
  let { table, index, readonly = false, onchange }: { table: Table; index: number; readonly?: boolean; onchange: (t: Table) => void } = $props();
  const rows = $derived(Math.max(0, ...table.columns.map((c) => c.values.length)));

  function setCell(ci: number, ri: number, raw: string) {
    const t = raw.trim();
    const n = t === '' ? null : Number(t);
    if (n != null && !Number.isFinite(n)) return;
    const columns = table.columns.map((c, j) => {
      const values = [...c.values];
      while (values.length < rows) values.push(null);
      if (j === ci) values[ri] = n;
      return { name: c.name, values };
    });
    onchange({ columns });
  }
  function addRow() {
    onchange({ columns: table.columns.map((c) => ({ name: c.name, values: [...c.values, null] })) });
  }
  const cell = (ci: number, ri: number) => {
    const v = table.columns[ci]?.values[ri];
    return v == null ? '' : String(v);
  };
</script>

<div class="mt-2 overflow-hidden rounded-md border border-line">
  <table class="w-full border-collapse text-sm" aria-label="Table in row {index}">
    <thead>
      <tr>
        {#each table.columns as c (c.name)}
          <th scope="col" class="num h-8 border-b border-line bg-surface-2 px-2 text-left text-xs font-semibold text-ink-2">{c.name}</th>
        {/each}
      </tr>
    </thead>
    <tbody>
      {#each { length: rows } as _, ri (ri)}
        <tr>
          {#each table.columns as c, ci (c.name)}
            <td class="border-b border-line p-0 {ci > 0 ? 'border-l' : ''}">
              {#if readonly}
                <span class="num block px-2 py-1 text-right">{cell(ci, ri)}</span>
              {:else}
                <input
                  class="num h-8 w-full bg-transparent px-2 text-right outline-none focus:bg-accent-soft"
                  inputmode="decimal"
                  aria-label="{c.name} row {ri + 1}"
                  value={cell(ci, ri)}
                  onchange={(e) => setCell(ci, ri, e.currentTarget.value)}
                />
              {/if}
            </td>
          {/each}
        </tr>
      {/each}
    </tbody>
  </table>
  {#if !readonly}
    <button type="button" class="w-full px-2 py-1.5 text-left text-xs text-ink-2 hover:bg-surface-2" onclick={addRow}>+ Add row</button>
  {/if}
</div>
