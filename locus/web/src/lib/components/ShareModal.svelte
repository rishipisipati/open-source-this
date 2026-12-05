<script lang="ts">
  import { untrack } from 'svelte';
  import { api, unwrap, reason } from '../api/client';
  import type { AssessmentProfile, ProfileFeature } from '../api/types';
  import { toasts } from '../stores/toast.svelte';
  import { FEATURES, DEFAULT_PROFILE } from '../graph/profile';
  import Modal from './Modal.svelte';
  import Button from './Button.svelte';
  import Tabs from './Tabs.svelte';
  import Segmented from './Segmented.svelte';

  // Share settings for one graph: public switch + assessment profile (PUT /share), link and iframe snippet.
  let {
    open,
    graphId,
    title,
    slug = $bindable(null),
    profile = $bindable(DEFAULT_PROFILE),
    onclose,
  }: { open: boolean; graphId: number; title: string; slug: string | null; profile?: AssessmentProfile; onclose: () => void } = $props();

  let busy = $state(false);
  let tab = $state<'link' | 'embed'>('link');
  const origin = typeof location !== 'undefined' ? location.origin : '';
  const link = $derived(slug ? `${origin}/s/${slug}` : '');
  const esc = (s: string) => s.replace(/&/g, '&amp;').replace(/"/g, '&quot;').replace(/</g, '&lt;');
  const snippet = $derived(slug ? `<iframe src="${origin}/embed/${slug}" width="800" height="500" style="border:0" title="${esc(title)}" loading="lazy"></iframe>` : '');

  async function toggle() {
    if (busy) return;
    busy = true;
    try {
      const r = await unwrap(api.PUT('/api/graphs/{id}/share', { params: { path: { id: graphId } }, body: { public: !slug } }));
      slug = r.share_slug ?? null;
      profile = r.profile;
      confirmed = r.profile;
    } catch (e) {
      toasts.error(`Could not change sharing. ${reason(e)}`);
    } finally {
      busy = false;
    }
  }

  // Profile edits are optimistic: the UI changes at once, a failed save reverts to the last
  // profile the server confirmed. Only the newest request may revert or confirm.
  let confirmed: AssessmentProfile = $state.snapshot(profile) as AssessmentProfile;
  let seq = 0;
  async function saveProfile(next: AssessmentProfile) {
    profile = next;
    const mine = ++seq;
    try {
      const r = await unwrap(api.PUT('/api/graphs/{id}/share', { params: { path: { id: graphId } }, body: { public: true, profile: next } }));
      if (mine !== seq) return;
      confirmed = r.profile;
      profile = r.profile;
      slug = r.share_slug ?? slug;
    } catch (e) {
      if (mine !== seq) return;
      profile = confirmed;
      toasts.error(`Could not save the assessment profile. ${reason(e)}`);
    }
  }
  function setMode(mode: AssessmentProfile['mode']) {
    if (mode !== profile.mode) void saveProfile({ mode, disabled: [...profile.disabled] });
  }
  function setOff(f: ProfileFeature, off: boolean) {
    const set = new Set(profile.disabled);
    if (off) set.add(f);
    else set.delete(f);
    // keep the documented order so the summary reads the same everywhere
    void saveProfile({ mode: profile.mode, disabled: FEATURES.map((x) => x.value).filter((v) => set.has(v)) });
  }
  const offLabel = (l: string) => `Turn off ${l.toLowerCase()}`;
  // re-sync the revert point whenever the modal opens (the workspace may have reloaded the graph)
  $effect(() => {
    if (open) confirmed = untrack(() => $state.snapshot(profile) as AssessmentProfile);
  });

  async function copy(text: string, what: string) {
    try {
      await navigator.clipboard.writeText(text);
      toasts.success(`${what} copied`);
    } catch {
      toasts.warn('Copy is blocked here. Select the text and copy it manually.');
    }
  }
</script>

<Modal {open} title="Share this graph" {onclose} width={480}>
  <div class="flex items-center justify-between gap-3 rounded-md border border-line px-3 py-2.5">
    <span id="share-sw-label" class="text-sm text-ink">Anyone with the link can view</span>
    <button
      type="button"
      role="switch"
      aria-checked={Boolean(slug)}
      aria-labelledby="share-sw-label"
      aria-busy={busy}
      class="switch relative h-5 w-9 shrink-0 rounded-full"
      onclick={toggle}
    ><span class="knob absolute top-0.5 h-4 w-4 rounded-full bg-surface shadow-[var(--shadow-1)]"></span></button>
  </div>
  {#if slug}
    <div class="mt-4">
      <Tabs label="Share as" idPrefix="share" bind:value={tab} tabs={[{ value: 'link', label: 'Link' }, { value: 'embed', label: 'Embed' }]} />
      {#if tab === 'link'}
        <div id="share-panel-link" role="tabpanel" aria-labelledby="share-tab-link" class="mt-3 flex gap-2">
          <input class="u-input num min-w-0 flex-1 text-xs" readonly value={link} aria-label="Share link" onfocus={(e) => e.currentTarget.select()} />
          <Button onclick={() => copy(link, 'Link')}>Copy link</Button>
        </div>
      {:else}
        <div id="share-panel-embed" role="tabpanel" aria-labelledby="share-tab-embed" class="mt-3 flex flex-col items-end gap-2">
          <textarea class="u-input num h-20 w-full resize-none py-2 text-xs" readonly aria-label="Embed snippet" onfocus={(e) => e.currentTarget.select()}>{snippet}</textarea>
          <Button onclick={() => copy(snippet, 'Snippet')}>Copy snippet</Button>
        </div>
      {/if}
      <p class="mt-3 text-xs text-ink-3">Viewers can pan, zoom and play sliders. They cannot change your graph.</p>
    </div>
    <fieldset class="mt-5 border-t border-line pt-4" aria-labelledby="profile-title" data-testid="profile-section">
      <div class="flex items-center justify-between gap-3">
        <h3 id="profile-title" class="text-xs font-semibold text-ink-2">Assessment profile</h3>
        <Segmented label="Viewer mode" describedby="profile-mode-help" options={[{ value: 'view', label: 'View only' }, { value: 'explore', label: 'Explore' }]} value={profile.mode} onchange={setMode} />
      </div>
      <dl id="profile-mode-help" class="mt-2 grid grid-cols-[auto_1fr] gap-x-2 gap-y-0.5 text-xs">
        <dt class="font-semibold {profile.mode === 'view' ? 'text-ink' : 'text-ink-3'}">View only</dt>
        <dd class={profile.mode === 'view' ? 'text-ink-2' : 'text-ink-3'}>Viewers pan, zoom and play sliders.</dd>
        <dt class="font-semibold {profile.mode === 'explore' ? 'text-ink' : 'text-ink-3'}">Explore</dt>
        <dd class={profile.mode === 'explore' ? 'text-ink-2' : 'text-ink-3'}>Viewers may also add their own rows, never saved.</dd>
      </dl>
      <ul class="mt-3 grid grid-cols-2 gap-x-4 gap-y-1" aria-label="Features">
        {#each FEATURES as f (f.value)}
          <li>
            <label class="flex h-8 cursor-pointer items-center gap-2 text-sm">
              <input type="checkbox" class="check h-4 w-4 shrink-0" checked={profile.disabled.includes(f.value)} onchange={(e) => setOff(f.value, e.currentTarget.checked)} />
              {offLabel(f.label)}
            </label>
          </li>
        {/each}
      </ul>
      <p class="mt-2 text-xs text-ink-3">The engine enforces these on the link and the embed, not just the interface.</p>
    </fieldset>
  {:else}
    <p class="mt-3 text-sm text-ink-2">Only you can open this graph.</p>
  {/if}
  {#snippet footer()}<Button variant="primary" onclick={onclose}>Done</Button>{/snippet}
</Modal>

<style>
  .switch {
    background: var(--u-line-strong);
    transition: background-color 160ms;
  }
  .switch[aria-checked='true'] {
    background: var(--u-accent);
  }
  .knob {
    left: 2px;
    transition: left 160ms var(--ease-out-quick);
  }
  .switch[aria-checked='true'] .knob {
    left: 18px;
  }
  .check {
    accent-color: var(--u-accent);
  }
</style>
