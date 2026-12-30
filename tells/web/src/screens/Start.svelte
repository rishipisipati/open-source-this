<script lang="ts">
  import { engine } from '../lib/engine.svelte';
  import type { SkipReason } from '../lib/protocol';

  let input: HTMLInputElement;
  let over = $state(false);

  function take(list: FileList | null | undefined) {
    if (!list || list.length === 0) return;
    engine.addFiles(Array.from(list));
    // The input keeps no reference once the files are handed over.
    input.value = '';
  }

  const REASON: Partial<Record<SkipReason, string>> = {
    html_export: 'It is an HTML export. Request it again and choose JSON.',
    unknown_type: 'It is not a ZIP, JSON or WhatsApp text file.',
    truncated_json: 'The file is damaged or incomplete.',
    invalid_json: 'The file is damaged or incomplete.',
    unreadable: 'The file is damaged or incomplete.',
    empty: 'Nothing in it is data this app reads.',
    unrecognized_shape: 'Nothing in it is data this app reads.',
    too_large: 'Part of it is too large to unpack here.',
    encrypted_zip: 'The ZIP is password protected.',
    unsupported_compression: 'The ZIP uses a compression this app cannot read.',
    engine_error: 'Reading it stopped unexpectedly.',
  };
  const failures = $derived(
    engine.importFailed
      ? [...new Set((engine.view?.coverage.skipped ?? []).map((s) => REASON[s.reason] ?? 'Nothing in it is data this app reads.'))]
      : [],
  );
  const htmlHint = $derived(engine.view?.coverage.notices.some((n) => n.code === 'html_export') ?? false);
</script>

<h1 id="screen-title" tabindex="-1" class="serif text-2xl sm:text-3xl">See your own habits in your Meta exports</h1>
<p class="mt-4 text-base">
  Drop in your Facebook, Instagram or WhatsApp export. It is read in this browser tab and never uploaded.
</p>

<div
  class={['drop mt-8', (over) && 'over']}
  role="group"
  aria-labelledby="drop-label"
  ondragover={(e) => {
    e.preventDefault();
    over = true;
  }}
  ondragleave={() => (over = false)}
  ondrop={(e) => {
    e.preventDefault();
    over = false;
    take(e.dataTransfer?.files);
  }}
>
  <p id="drop-label" class="text-base">Drop ZIP, JSON or WhatsApp text files here</p>
  <button type="button" class="btn btn-primary mt-4" onclick={() => input.click()}>Choose files</button>
  <input
    bind:this={input}
    class="sr-only"
    type="file"
    multiple
    accept=".zip,.json,.txt"
    autocomplete="off"
    tabindex="-1"
    aria-label="Choose files"
    data-testid="file-input"
    onchange={(e) => take(e.currentTarget.files)}
  />
</div>

{#if failures.length > 0}
  <div class="mt-4 text-sm text-danger" role="alert">
    {#each failures as f (f)}<p>A file could not be read. {f}</p>{/each}
    <p class="mt-1 text-ink">Other files were still read.</p>
  </div>
{/if}
{#if htmlHint}
  <p class="mt-4 text-sm">One export is in HTML. This app reads the JSON version: request the export again and choose JSON.</p>
{/if}

<div class="mt-6 flex flex-wrap items-center gap-x-4 gap-y-2">
  <button type="button" class="btn btn-secondary" onclick={() => engine.loadSample()}>Try it with sample data</button>
  <span class="text-sm text-muted">A fictional person, made up in this tab.</span>
</div>

<h2 class="serif mt-14 text-xl">Get your files</h2>
<div class="mt-4 grid border-t border-rule">
  <details class="rule-b py-3">
    <summary class="font-medium">Facebook and Instagram</summary>
    <p class="mt-2 text-sm">
      Accounts Center, Your information and permissions, Export your information. Choose JSON and All time. The
      download link expires after 4 days.
    </p>
  </details>
  <details class="rule-b py-3" open>
    <summary class="font-medium">Encrypted Messenger chats are a separate download</summary>
    <p class="mt-2 text-sm">
      The main Facebook export leaves out most recent personal chats. In Messenger, open Privacy &amp; safety,
      End-to-end encrypted chats, Message storage, Download secure storage data. Without it, chats can look like they
      stopped in 2023.
    </p>
  </details>
  <details class="rule-b py-3">
    <summary class="font-medium">WhatsApp</summary>
    <p class="mt-2 text-sm">On your phone, open a chat and export it. Do this once for each chat you want.</p>
  </details>
</div>

<style>
  .drop {
    border: 1px dashed var(--color-control); border-radius: var(--radius-lg); padding: 3rem 1.5rem;
    text-align: center; background: var(--color-sheet);
    transition: border-color var(--duration-fast) var(--ease-standard);
  }
  .drop.over { border-style: solid; border-color: var(--color-accent); }
</style>
