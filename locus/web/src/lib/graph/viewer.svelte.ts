// Graph viewer state shared by the Shared view and the Embed: a local copy of the public graph,
// the evaluate loop (POST /api/public/graphs/{slug}/evaluate, which enforces the link's
// assessment profile), slider playback and the row operations a viewer may use (sliders, play,
// visibility). In explore mode the viewer may add rows of their own: kept in memory, never saved.
import type { AssessmentProfile, Expression, GraphState, EvaluateResponse, EvaluateRequest, Viewport } from '../api/types';
import type { RowOps } from '../components/graph/ExpressionRow.svelte';
import { tick } from 'svelte';
import { EvalLoop } from './loop.svelte';
import { Player } from './player.svelte';
import { buildLayers, evalRequest, evaluatePublic, resultsById } from './engine';
import { newId, nextColor } from './ids';
import { fmtStep } from './num';
import { DEFAULT_PROFILE } from './profile';
import type { Size } from './view';

export class Viewer {
  state = $state<GraphState>() as GraphState;
  /** The viewer's own rows (explore mode only). Never sent anywhere but the engine. */
  local = $state<Expression[]>([]);
  readonly profile: AssessmentProfile;
  player = new Player();
  loop: EvalLoop<EvaluateRequest, EvaluateResponse>;
  all = $derived([...(this.state?.expressions ?? []), ...this.local]);
  results = $derived(resultsById(this.loopResult(), this.all));
  layers = $derived(buildLayers(this.all, this.results));
  private view: Viewport | null = null;
  private size: Size | null = null;

  constructor(state: GraphState, slug: string, profile: AssessmentProfile = DEFAULT_PROFILE) {
    this.state = $state.snapshot(state) as GraphState;
    this.profile = profile;
    this.loop = new EvalLoop((req) => evaluatePublic(slug, req), {
      onResult: () => {
        if (this.player.any)
          requestAnimationFrame(() => {
            this.player.step();
            this.refresh(true);
          });
      },
    });
  }

  private loopResult() {
    return this.loop?.result ?? null;
  }

  settle = (view: Viewport, size: Size) => {
    this.view = view;
    this.size = size;
    this.refresh(true);
  };

  refresh(immediate = false) {
    if (!this.view || !this.size) return;
    const exprs = $state.snapshot(this.all) as Expression[];
    this.loop.request(evalRequest(exprs, this.view, this.size, this.state.settings.degrees ?? false, this.player.overrides()), immediate);
  }

  get explore() {
    return this.profile.mode === 'explore';
  }

  private find(id: string) {
    return this.all.find((e) => e.id === id);
  }
  private localIndex(id: string) {
    return this.local.findIndex((e) => e.id === id);
  }
  private focusRow(id: string | undefined) {
    if (!id) return;
    void tick().then(() => document.getElementById(`expr-input-${id}`)?.focus());
  }

  /** Append (or insert after `afterId`) an empty row of the viewer's own and focus it. */
  addLocal = (afterId?: string, text = '') => {
    if (!this.explore) return;
    const row: Expression = { id: newId(), text, color: nextColor(this.all) };
    const i = afterId ? this.localIndex(afterId) : -1;
    if (i >= 0) this.local.splice(i + 1, 0, row);
    else this.local.push(row);
    this.focusRow(row.id);
    if (text) this.refresh(true);
    return row.id;
  };

  ops: RowOps = {
    text: () => {},
    enter: () => {},
    move: () => {},
    reorder: () => {},
    remove: () => {},
    escape: () => {},
    style: () => {},
    duplicate: () => {},
    addSlider: () => {},
    bounds: () => {},
    table: () => {},
    focus: () => {},
    toggleHidden: (id) => {
      const e = this.find(id);
      if (e) e.hidden = !e.hidden;
      this.refresh(true);
    },
    slider: (id, name, value) => {
      const e = this.find(id);
      const r = this.results.get(id);
      if (!e) return;
      this.player.stop(id);
      const step = e.slider?.step ?? r?.slider?.step ?? 0.1;
      e.text = `${name} = ${fmtStep(value, step)}`;
      if (!e.slider && r?.slider) e.slider = { min: r.slider.min, max: r.slider.max, step: r.slider.step };
      this.refresh(true);
    },
    play: (id, from) => {
      const e = this.find(id);
      const r = this.results.get(id);
      if (!e || !r?.slider) return;
      if (this.player.playing(id)) {
        const t = this.player.stop(id);
        if (t) e.text = t;
        this.refresh(true);
      } else {
        const b = e.slider ?? r.slider;
        this.player.start(id, r.slider.name, from ?? r.slider.value, b);
        this.player.step();
        this.refresh(true);
      }
    },
    speed: (id, s) => this.player.setSpeed(id, s),
  };

  /** Row ops for the viewer's own rows: editing works, nothing is saved. */
  localOps: RowOps = {
    ...this.ops,
    text: (id, text) => {
      const e = this.local.find((r) => r.id === id);
      if (!e) return;
      e.text = text;
      this.refresh();
    },
    enter: (id) => {
      const i = this.localIndex(id);
      const next = this.local[i + 1];
      if (next && next.text === '') this.focusRow(next.id);
      else this.addLocal(id);
    },
    move: (id, dir) => this.focusRow(this.local[this.localIndex(id) + dir]?.id),
    reorder: (id, dir) => {
      const i = this.localIndex(id);
      const j = i + dir;
      if (i < 0 || j < 0 || j >= this.local.length) return;
      const [row] = this.local.splice(i, 1);
      if (row) this.local.splice(j, 0, row);
      this.focusRow(id);
      this.refresh(true);
    },
    remove: (id) => {
      const i = this.localIndex(id);
      if (i < 0) return;
      this.player.stop(id);
      this.local.splice(i, 1);
      this.focusRow(this.local[Math.max(0, i - 1)]?.id);
      this.refresh(true);
    },
    escape: () => (document.activeElement as HTMLElement | null)?.blur(),
    style: (id, s) => {
      const e = this.local.find((r) => r.id === id);
      if (e) e.line_style = s;
    },
    duplicate: (id) => {
      const e = this.local.find((r) => r.id === id);
      if (e) this.addLocal(id, e.text);
    },
    addSlider: (name, afterId) => {
      if (this.localIndex(afterId) < 0) return;
      this.addLocal(undefined, `${name} = 1`);
    },
    bounds: (id, b) => {
      const e = this.local.find((r) => r.id === id);
      if (!e) return;
      e.slider = { ...b };
      this.refresh(true);
    },
    table: (id, t) => {
      const e = this.local.find((r) => r.id === id);
      if (!e) return;
      e.table = t;
      this.refresh();
    },
  };

  dispose() {
    this.loop.dispose();
  }
}
