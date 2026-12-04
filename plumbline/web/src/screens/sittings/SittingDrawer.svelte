<script lang="ts">
  import { untrack } from 'svelte';
  import { api, toApiError, unwrap, type FormSummary, type Sitting, type Schemas } from '../../lib/api/client';
  import { toast } from '../../lib/toast.svelte';
  import Button from '../../lib/components/Button.svelte';
  import Drawer from '../../lib/components/Drawer.svelte';
  import Input from '../../lib/components/Input.svelte';
  import Select from '../../lib/components/Select.svelte';

  interface Props {
    open: boolean;
    sitting: Sitting | null;
    onsaved: (s: Sitting) => void;
  }
  let { open = $bindable(), sitting, onsaved }: Props = $props();

  let forms = $state<FormSummary[]>([]);
  let name = $state('');
  let formId = $state<string | number>('');
  let opens = $state('');
  let closes = $state('');
  let capacity = $state<string | number>(40);
  let duration = $state<string | number>(90);
  let busy = $state(false);
  let errors = $state<Record<string, string>>({});
  const started = $derived(!!sitting && sitting.candidates.some((c) => c.attempt_status !== 'not_started'));

  function local(iso: string): string {
    const d = new Date(iso);
    const p = (n: number) => String(n).padStart(2, '0');
    return `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())}T${p(d.getHours())}:${p(d.getMinutes())}`;
  }
  $effect(() => {
    if (!open) return;
    const s = sitting;
    untrack(() => reset(s));
  });
  function reset(sitting: Sitting | null) {
    errors = {};
    unwrap(api.GET('/api/forms', { params: { query: { status: 'published' } } }))
      .then((f) => (forms = f))
      .catch(() => (forms = []));
    if (sitting) {
      name = sitting.name;
      formId = sitting.form_id;
      opens = local(sitting.opens_at);
      closes = local(sitting.closes_at);
      capacity = sitting.capacity;
      duration = sitting.duration_minutes;
    } else {
      const start = new Date(Date.now() + 7 * 86400000);
      start.setHours(8, 0, 0, 0);
      const end = new Date(start.getTime() + 4 * 86400000 + 12 * 3600000);
      name = '';
      formId = '';
      opens = local(start.toISOString());
      closes = local(end.toISOString());
      capacity = 40;
      duration = 90;
    }
  }

  function validate(): boolean {
    const e: Record<string, string> = {};
    if (!name.trim()) e.name = 'Name the sitting.';
    if (formId === '') e.form_id = 'Choose a published form.';
    if (!opens) e.opens_at = 'Set when the window opens.';
    if (!closes) e.closes_at = 'Set when the window closes.';
    if (opens && closes && new Date(closes) <= new Date(opens)) e.closes_at = 'The window must close after it opens.';
    if (!(Number(capacity) >= 1)) e.capacity = 'At least 1 seat.';
    if (!(Number(duration) >= 1)) e.duration_minutes = 'At least 1 minute.';
    errors = e;
    return Object.keys(e).length === 0;
  }

  async function submit(ev: SubmitEvent) {
    ev.preventDefault();
    if (!validate()) return;
    busy = true;
    const body: Schemas['SittingFields'] = {
      name: name.trim(),
      form_id: Number(formId),
      opens_at: new Date(opens).toISOString(),
      closes_at: new Date(closes).toISOString(),
      capacity: Number(capacity),
      duration_minutes: Number(duration),
    };
    try {
      let s: Sitting;
      if (sitting) {
        if (started) {
          delete body.form_id;
          delete body.duration_minutes;
        }
        s = await unwrap(api.PATCH('/api/sittings/{sittingId}', { params: { path: { sittingId: sitting.id } }, body }));
        toast.success(`Sitting ${s.name} saved.`);
      } else {
        // SittingCreate is `SittingFields & Record<string, never>` in the generated types.
        s = await unwrap(api.POST('/api/sittings', { body: body as never }));
        toast.success(`Sitting ${s.name} scheduled.`);
      }
      open = false;
      onsaved(s);
    } catch (e) {
      const err = toApiError(e);
      if (err.problem?.errors?.length) {
        const m: Record<string, string> = {};
        for (const f of err.problem.errors) m[f.field] = f.message;
        errors = m;
      }
      toast.error(
        err.code === 'sitting-started'
          ? 'Form and duration cannot change after the first candidate starts.'
          : `Could not save the sitting. ${err.status === 0 ? 'The server did not respond.' : (err.problem?.detail ?? err.message)}`,
      );
    } finally {
      busy = false;
    }
  }
</script>

<Drawer {open} title={sitting ? 'Edit sitting' : 'New sitting'} onclose={() => (open = false)} testid="sitting-drawer">
  <form id="sitting-form" class="flex flex-col gap-4" onsubmit={submit} novalidate>
    <Input label="Name" bind:value={name} error={errors.name} placeholder="January window" data-autofocus />
    <Select
      label="Published form"
      options={forms.map((f) => ({ value: f.id, label: `${f.name} (${f.length} items, cut ${f.cut_score})` }))}
      placeholder={forms.length ? 'Choose a form' : 'No published forms'}
      bind:value={formId}
      disabled={started}
    />
    {#if errors.form_id}<p class="-mt-3 text-xs text-danger-fg">{errors.form_id}</p>{/if}
    <div class="grid grid-cols-2 gap-3">
      <Input label="Opens" type="datetime-local" bind:value={opens} error={errors.opens_at} />
      <Input label="Closes" type="datetime-local" bind:value={closes} error={errors.closes_at} />
    </div>
    <div class="grid grid-cols-2 gap-3">
      <Input label="Seats" type="number" min="1" bind:value={capacity} error={errors.capacity} mono />
      <Input label="Duration (minutes)" type="number" min="1" bind:value={duration} error={errors.duration_minutes} disabled={started} mono help="Accommodated candidates get more." />
    </div>
    {#if started}<p class="text-xs text-fg-muted">A candidate has started, so the form and duration are fixed.</p>{/if}
  </form>
  {#snippet footer()}
    <span class="flex-1"></span>
    <Button variant="ghost" onclick={() => (open = false)}>Cancel</Button>
    <Button variant="primary" type="submit" form="sitting-form" loading={busy}>{sitting ? 'Save sitting' : 'Schedule sitting'}</Button>
  {/snippet}
</Drawer>
