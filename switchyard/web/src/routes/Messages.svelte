<script lang="ts">
  // Messages: templates per channel, API-rendered preview against a profile, channel guardrails.
  import { onMount } from 'svelte';
  import { ApiError, api, reason, unwrap } from '../lib/api/client';
  import type { Channel, Guardrails, ProfileSummary, Template, TemplatePreview } from '../lib/api/types';
  import Button from '../lib/components/Button.svelte';
  import EmptyState from '../lib/components/EmptyState.svelte';
  import ErrorState from '../lib/components/ErrorState.svelte';
  import Input from '../lib/components/Input.svelte';
  import Kbd from '../lib/components/Kbd.svelte';
  import Select from '../lib/components/Select.svelte';
  import Skeleton from '../lib/components/Skeleton.svelte';
  import Spinner from '../lib/components/Spinner.svelte';
  import Tabs from '../lib/components/Tabs.svelte';
  import { isTyping } from '../lib/components/rowNav';
  import { relative } from '../lib/format';
  import { router } from '../lib/router.svelte';
  import { toasts } from '../lib/stores/toast.svelte';

  const q0 = router.query.get('channel');
  let channel = $state<Channel>(q0 === 'sms' || q0 === 'push' ? q0 : 'email');
  let templates = $state<Template[] | null>(null);
  let loadErr = $state<string | null>(null);
  let profiles = $state<ProfileSummary[]>([]);
  let profileId = $state('');
  let guard = $state<Guardrails | null>(null);
  let guardErr = $state<string | null>(null);

  async function load() {
    loadErr = null;
    templates = null;
    const ch = channel;
    try {
      const t = await unwrap(api.GET('/api/templates', { params: { query: { channel: ch } } }));
      if (ch !== channel) return;
      templates = t;
      const want = Number(router.query.get('id'));
      const pick = t.find((x) => x.id === want) ?? t[0];
      if (pick) select(pick);
      else editing = false;
    } catch (e) {
      loadErr = reason(e);
    }
  }
  onMount(() => {
    void unwrap(api.GET('/api/profiles', { params: { query: { page_size: 20 } } }))
      .then((p) => {
        profiles = p.items;
        if (!profileId && p.items[0]) profileId = String(p.items[0].id);
      })
      .catch(() => {});
    void loadGuard();
  });
  $effect(() => {
    void channel;
    router.setQuery({ channel: channel === 'email' ? null : channel });
    void load();
  });

  // ---- editor ----
  let editing = $state(false);
  let selectedId = $state<number | null>(null);
  let name = $state('');
  let subject = $state('');
  let body = $state('');
  let nameErr = $state<string | null>(null);
  let saving = $state(false);

  function select(t: Template) {
    editing = true;
    selectedId = t.id;
    name = t.name;
    subject = t.subject ?? '';
    body = t.body;
    nameErr = null;
    router.setQuery({ id: String(t.id) });
  }
  function startNew() {
    editing = true;
    selectedId = null;
    name = '';
    subject = channel === 'email' ? 'Welcome, {{ first_name | default: "there" }}' : '';
    body = 'Hi {{ first_name | default: "there" }},\n\n';
    nameErr = null;
    router.setQuery({ id: null });
  }
  async function save() {
    saving = true;
    nameErr = null;
    const input = { name: name.trim(), channel, subject: channel === 'email' ? subject : null, body };
    try {
      const t = selectedId == null
        ? await unwrap(api.POST('/api/templates', { body: input }))
        : await unwrap(api.PUT('/api/templates/{id}', { params: { path: { id: selectedId } }, body: input }));
      toasts.success('Template saved');
      const list = await unwrap(api.GET('/api/templates', { params: { query: { channel } } }));
      templates = list;
      select(list.find((x) => x.id === t.id) ?? t);
    } catch (e) {
      if (e instanceof ApiError) nameErr = e.fieldErrors('name')[0] ?? (e.status === 409 ? e.message : null);
      toasts.error(`Not saved: ${reason(e)}`);
    } finally {
      saving = false;
    }
  }

  // ---- preview (debounced, rendered by the API) ----
  let preview = $state<TemplatePreview | null>(null);
  let previewErr = $state<string | null>(null);
  let previewing = $state(false);
  let ptimer: ReturnType<typeof setTimeout> | undefined;
  let pctrl: AbortController | null = null;
  $effect(() => {
    const req = { channel, subject: channel === 'email' ? subject : null, body, profile_id: Number(profileId) };
    if (!editing || !profileId) return;
    clearTimeout(ptimer);
    previewing = true;
    ptimer = setTimeout(async () => {
      pctrl?.abort();
      const c = new AbortController();
      pctrl = c;
      try {
        const p = await unwrap(api.POST('/api/templates/preview', { body: req, signal: c.signal }));
        if (c.signal.aborted) return;
        preview = p;
        previewErr = null;
      } catch (e) {
        if (c.signal.aborted) return;
        previewErr = reason(e);
      } finally {
        if (pctrl === c) previewing = false;
      }
    }, 200);
  });
  const profileName = $derived(profiles.find((p) => String(p.id) === profileId)?.name ?? 'this profile');
  const errLines = $derived(new Set((preview?.errors ?? []).filter((e) => e.field === 'body').map((e) => e.line)));

  // ---- guardrails ----
  let capOn = $state(true);
  let capMax = $state('2');
  let capHours = $state('24');
  let quietOn = $state(true);
  let quietStart = $state('22:00');
  let quietEnd = $state('08:00');
  let quietChannels = $state<Channel[]>([]);
  let tz = $state('UTC');
  let gSaving = $state(false);
  let gErrors = $state<Record<string, string[]>>({});
  async function loadGuard() {
    guardErr = null;
    try {
      const g = await unwrap(api.GET('/api/guardrails'));
      guard = g;
      capOn = g.frequency_cap.enabled;
      capMax = String(g.frequency_cap.max_messages);
      capHours = String(g.frequency_cap.window_hours);
      quietOn = g.quiet_hours.enabled;
      quietStart = g.quiet_hours.start;
      quietEnd = g.quiet_hours.end;
      quietChannels = [...g.quiet_hours.channels];
      tz = g.default_timezone;
    } catch (e) {
      guardErr = reason(e);
    }
  }
  async function saveGuard() {
    gSaving = true;
    gErrors = {};
    try {
      guard = await unwrap(api.PUT('/api/guardrails', {
        body: {
          frequency_cap: { enabled: capOn, max_messages: Number(capMax), window_hours: Number(capHours) },
          quiet_hours: { enabled: quietOn, start: quietStart, end: quietEnd, channels: quietChannels },
          default_timezone: tz,
        },
      }));
      toasts.success('Guardrails updated. They apply to the next simulation.');
    } catch (e) {
      if (e instanceof ApiError) gErrors = e.problem?.errors ?? {};
      toasts.error(`Guardrails not saved: ${reason(e)}`);
    } finally {
      gSaving = false;
    }
  }
  const ge = (k: string) => (gErrors[k] ?? []).join(' ') || null;

  function onkeydown(e: KeyboardEvent) {
    if (e.defaultPrevented || e.metaKey || e.ctrlKey || e.altKey || isTyping(e) || document.querySelector('[aria-modal="true"]')) return;
    if (e.key === 'n') { e.preventDefault(); startNew(); }
  }
  const CHANNEL_LABEL: Record<Channel, string> = { email: 'Email', sms: 'SMS', push: 'Push' };
</script>

<svelte:window {onkeydown} />

<div class="mx-auto flex w-full max-w-7xl flex-col gap-4 px-6 py-6">
  <div class="flex items-end gap-3">
    <div class="flex-1">
      <h1 class="text-xl font-[650]">Messages</h1>
      <p class="mt-1 text-ink-2">Templates per channel, rendered by the server exactly as journeys send them.</p>
    </div>
    <Button variant="primary" aria-keyshortcuts="N" onclick={startNew}>New template <Kbd>N</Kbd></Button>
  </div>

  <div class="grid grid-cols-[1fr_300px] items-start gap-4">
    <div class="flex min-w-0 flex-col gap-3">
      <div class="border-b border-line">
        <Tabs label="Channel" idPrefix="msg" bind:value={channel} tabs={[{ value: 'email', label: 'Email' }, { value: 'sms', label: 'SMS' }, { value: 'push', label: 'Push' }]} />
      </div>
      <div id="msg-panel-{channel}" role="tabpanel" aria-labelledby="msg-tab-{channel}" class="flex flex-col gap-3">
        {#if loadErr}
          <ErrorState message="Could not load templates. {loadErr}" onretry={load} />
        {:else if !templates}
          <div class="u-card grid grid-cols-[200px_1fr] gap-4 p-4" aria-busy="true" aria-label="Loading templates">
            <div class="flex flex-col gap-3"><Skeleton /><Skeleton width="70%" /><Skeleton width="80%" /></div>
            <div class="flex flex-col gap-3"><Skeleton height={28} /><Skeleton height={120} /></div>
          </div>
        {:else if templates.length === 0 && !editing}
          <div class="u-card flex flex-col items-center px-6 pt-10">
            <h2 class="text-lg font-semibold">No templates for this channel</h2>
            <EmptyState compact message="Write a message once and reuse it in any journey step.">
              {#snippet action()}<Button variant="primary" onclick={startNew}>New template</Button>{/snippet}
            </EmptyState>
          </div>
        {:else}
          <div class="grid grid-cols-[200px_1fr] items-start gap-4">
            <nav class="u-card p-1" aria-label="{CHANNEL_LABEL[channel]} templates">
              <ul>
                {#each templates as t (t.id)}
                  <li>
                    <a
                      href="/messages?channel={channel}&id={t.id}"
                      onclick={(e) => { e.preventDefault(); select(t); }}
                      aria-current={selectedId === t.id ? 'true' : undefined}
                      class="block rounded-sm px-2.5 py-2 hover:bg-surface-2 {selectedId === t.id ? 'bg-accent-soft text-accent-ink' : ''}"
                    >
                      <span class="block truncate font-medium">{t.name}</span>
                      <span class="num block text-2xs text-ink-2">updated {relative(t.updated_at)}</span>
                    </a>
                  </li>
                {/each}
                {#if selectedId == null && editing}<li class="rounded-sm bg-accent-soft px-2.5 py-2 font-medium text-accent-ink">New template</li>{/if}
              </ul>
            </nav>
            <div class="flex min-w-0 flex-col gap-3">
              <section class="u-card flex flex-col gap-3 p-4" aria-label="Template editor">
                <Input label="Name" bind:value={name} error={nameErr} />
                {#if channel === 'email'}<Input label="Subject" bind:value={subject} />{/if}
                <div class="flex flex-col gap-1">
                  <label for="tpl-body" class="text-xs text-ink-2">Body</label>
                  <textarea id="tpl-body" bind:value={body} rows="8" class="u-input num h-auto py-2 leading-5" aria-describedby="tpl-hint"></textarea>
                  <p id="tpl-hint" class="text-xs text-ink-3">Personalise with <code class="num">{'{{ first_name | default: "there" }}'}</code>. Unknown variables fail the preview.</p>
                </div>
                <div class="flex justify-end"><Button variant="primary" loading={saving} onclick={save}>Save template</Button></div>
              </section>
              <section class="u-card flex flex-col gap-3 p-4" aria-label="Preview">
                <div class="flex items-end gap-3">
                  <h2 class="u-section-h my-0 flex-1">Preview</h2>
                  <Select label="Render for profile" class="w-56" bind:value={profileId} options={profiles.map((p) => ({ value: String(p.id), label: p.name }))} />
                </div>
                <div aria-live="polite" aria-busy={previewing && !preview ? 'true' : undefined}>
                  {#if !profileId}
                    <p class="text-ink-2">No profiles to render for yet.</p>
                  {:else if previewErr}
                    <p class="text-danger-ink">Preview failed: {previewErr}</p>
                  {:else if preview && !preview.ok}
                    {#each preview.errors as er, i (i)}<p class="text-danger-ink">Preview failed: {er.message}{er.field === 'subject' ? ' (subject)' : ''}.</p>{/each}
                    <ol class="num mt-2 rounded-md border border-line text-xs" aria-label="Body with the failing line marked">
                      {#each body.split('\n') as line, i (i)}
                        <li class="flex gap-3 px-2 py-0.5 {errLines.has(i + 1) ? 'bg-danger-soft text-ink' : 'text-ink-2'}"><span class="w-6 text-right text-ink-3">{i + 1}</span><span class="whitespace-pre-wrap">{line || ' '}</span>{#if errLines.has(i + 1)}<span class="sr-only">(error on this line)</span>{/if}</li>
                      {/each}
                    </ol>
                  {:else if preview}
                    <div class="rounded-md bg-surface-2 p-3 {previewing ? 'opacity-60' : ''}">
                      {#if preview.subject}<p class="font-semibold">{preview.subject}</p>{/if}
                      <p class="whitespace-pre-wrap">{preview.body}</p>
                    </div>
                    <p class="mt-1 text-xs text-ink-3">Rendered for {profileName}</p>
                  {:else}
                    <p class="flex items-center gap-2 text-ink-2"><Spinner /> Rendering...</p>
                  {/if}
                </div>
              </section>
            </div>
          </div>
        {/if}
      </div>
    </div>

    <section class="u-card flex flex-col gap-3 p-4" aria-labelledby="guard-h">
      <h2 id="guard-h" class="text-base font-semibold">Guardrails</h2>
      {#if guardErr}
        <ErrorState compact message="Could not load guardrails. {guardErr}" onretry={loadGuard} />
      {:else if !guard}
        <div class="flex flex-col gap-3" aria-busy="true" aria-label="Loading guardrails"><Skeleton /><Skeleton width="60%" /></div>
      {:else}
        <fieldset class="flex flex-col gap-2">
          <legend class="u-section-h mt-0">Frequency cap</legend>
          <label class="flex items-center gap-2"><input type="checkbox" bind:checked={capOn} /> Limit messages per profile</label>
          <div class="grid grid-cols-2 gap-2">
            <Input label="Max messages" numeric type="number" min="1" bind:value={capMax} disabled={!capOn} error={ge('frequency_cap.max_messages')} />
            <Input label="Per hours" numeric type="number" min="1" bind:value={capHours} disabled={!capOn} unit="h" error={ge('frequency_cap.window_hours')} />
          </div>
        </fieldset>
        <fieldset class="flex flex-col gap-2">
          <legend class="u-section-h">Quiet hours</legend>
          <label class="flex items-center gap-2"><input type="checkbox" bind:checked={quietOn} /> Defer messages at night (profile time)</label>
          <div class="grid grid-cols-2 gap-2">
            <Input label="From" type="time" bind:value={quietStart} disabled={!quietOn} error={ge('quiet_hours.start')} />
            <Input label="To" type="time" bind:value={quietEnd} disabled={!quietOn} error={ge('quiet_hours.end')} />
          </div>
          <div class="flex gap-3" role="group" aria-label="Channels with quiet hours">
            {#each ['email', 'sms', 'push'] as const as c (c)}
              <label class="flex items-center gap-1.5"><input type="checkbox" value={c} bind:group={quietChannels} disabled={!quietOn} /> {CHANNEL_LABEL[c]}</label>
            {/each}
          </div>
          <Input label="Fallback time zone" bind:value={tz} helper="Used when a profile has no time zone." error={ge('default_timezone')} />
        </fieldset>
        <div class="flex justify-end"><Button variant="primary" loading={gSaving} onclick={saveGuard}>Save guardrails</Button></div>
      {/if}
    </section>
  </div>
</div>
