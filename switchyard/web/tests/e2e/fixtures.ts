// Richer journey + simulation fixtures (the Prism mock returns one-node examples).
// Numbers here are test data standing in for the API's answers, not computed by the UI.
export const cartGraph = {
  goal: { event: 'purchase', within_days: 7 },
  nodes: [
    { id: 'entry', type: 'entry', title: 'Added to cart', position: { x: 0, y: 200 }, config: { segment_id: 1, trigger_event: 'add_to_cart', re_entry: 'after_exit' } },
    { id: 'hold', type: 'holdout', title: 'Holdout 10%', position: { x: 210, y: 200 }, config: { percent: 10, seed: 7 } },
    { id: 'wait', type: 'wait', title: 'Wait for purchase', position: { x: 420, y: 200 }, config: { event: 'purchase', timeout: { amount: 3, unit: 'hours' }, event_label: 'bought', timeout_label: 'timeout' } },
    { id: 'conv', type: 'exit', title: 'Exit: converted', position: { x: 640, y: 40 }, config: { reason: 'converted' } },
    { id: 'split', type: 'split', title: 'plan = pro ?', position: { x: 640, y: 330 }, config: { rule: { combinator: 'and', conditions: [{ kind: 'attribute', attribute: 'plan', operator: 'eq', value: 'pro' }] } } },
    { id: 'email', type: 'message', title: 'Email: Reminder', position: { x: 860, y: 200 }, config: { template_id: 1 } },
    { id: 'push', type: 'message', title: 'Push: Nudge', position: { x: 860, y: 450 }, config: { template_id: 1 } },
    { id: 'held', type: 'exit', title: 'Exit: held out', position: { x: 420, y: 450 }, config: { reason: 'held_out' } },
  ],
  edges: [
    { from: 'entry', port: 'out', to: 'hold' },
    { from: 'hold', port: 'treat', to: 'wait' },
    { from: 'hold', port: 'held', to: 'held' },
    { from: 'wait', port: 'event', to: 'conv' },
    { from: 'wait', port: 'timeout', to: 'split' },
    { from: 'split', port: 'yes', to: 'email' },
    { from: 'split', port: 'no', to: 'push' },
  ],
};

export const cartJourney = {
  id: 1, name: 'Cart abandonment', status: 'live', live_version: 3, revision: 7, has_unpublished_changes: true, active_enrollments: 212,
  graph: cartGraph,
  versions: [{ version: 3, published_at: '2026-11-20T09:00:00Z', published_by: 'Demo Admin', node_count: 8, active_enrollments: 212 }],
  validation: { valid: true, issues: [] },
  updated_at: '2026-11-26T10:00:00Z',
};

const counts: Record<string, [number, number, number]> = {
  entry: [4812, 0, 0], hold: [4812, 0, 0], wait: [4331, 0, 0], conv: [1142, 0, 0], split: [3189, 0, 0],
  email: [612, 561, 51], push: [2577, 2458, 119], held: [481, 0, 0],
};
const edgeCounts: Record<string, [number, number]> = {
  'entry:out': [4812, 1], 'hold:treat': [4331, 0.9], 'hold:held': [481, 0.1], 'wait:event': [1142, 0.26],
  'wait:timeout': [3189, 0.74], 'split:yes': [612, 0.19], 'split:no': [2577, 0.81],
};

/** A simulate answer for whatever graph was posted: known ids get counts, new ones get zero. */
export function simulateFor(graph: { nodes: { id: string }[]; edges: { from: string; port: string; to: string }[] }, trace = false) {
  return {
    ran: true,
    validation: { valid: true, issues: [] },
    meta: { window_from: '2026-11-12T10:00:00Z', window_to: '2026-11-26T10:00:00Z', events_replayed: 118402, profiles_total: 4812, profiles_replayed: 4812, elapsed_ms: 140 },
    totals: { entered: 4812, converted: 1142, sent: 3019, suppressed: 170, deferred: 52 },
    nodes: graph.nodes.map((n) => {
      const c = counts[n.id] ?? [graph.nodes.length > 8 ? 0 : 0, 0, 0];
      return { node_id: n.id, entered: c[0], sent: c[1], suppressed: c[2], deferred: 0, in_progress: 0 };
    }),
    edges: graph.edges.map((e) => {
      const c = edgeCounts[`${e.from}:${e.port}`] ?? [37, 0.01];
      return { ...e, count: c[0], share: c[1] };
    }),
    suppression_reasons: [{ reason: 'frequency_cap', count: 118 }, { reason: 'no_contact', count: 52 }],
    holdouts: [{ node_id: 'hold', treat: { profiles: 4331, converted: 1142, rate: 0.264 }, held: { profiles: 481, converted: 89, rate: 0.185 },
      uplift: { estimate: 0.079, ci_low: 0.042, ci_high: 0.116, confidence: 0.95, method: 'newcombe_wilson', sufficient_data: true } }],
    trace_candidates: [{ profile_id: 17, name: 'Ada Lovelace', end_node_id: 'push' }, { profile_id: 18, name: 'Grace Hopper', end_node_id: 'conv' }],
    trace: trace ? { source: 'simulated', profile_id: 17, profile_name: 'Ada Lovelace', journey_id: 1, version: null, steps: [
      { at: '2026-11-24T09:00:00Z', node_id: 'split', node_type: 'split', node_title: 'plan = pro ?', outcome: 'branched', port: 'no', text: 'Went to no',
        predicates: [{ text: "plan = 'pro' failed", passed: false }], reason: null, caused_by_outbox_id: null, deferred_until: null },
      { at: '2026-11-24T09:00:00Z', node_id: 'push', node_type: 'message', node_title: 'Push: Nudge', outcome: 'suppressed', port: null,
        text: "Frequency cap 2 / 24 h hit by 'Welcome #1' at 09:02", predicates: [], reason: 'frequency_cap', caused_by_outbox_id: 4411, deferred_until: null },
    ] } : null,
  };
}

import type { Page } from '@playwright/test';
/** Serve the rich journey + simulation over the mock. */
export async function richCanvas(page: Page) {
  await page.route('**/api/journeys/1', (r) => (r.request().method() === 'GET' ? r.fulfill({ json: cartJourney }) : r.fallback()));
  await page.route('**/api/journeys/1/simulate', async (r) => {
    const body = r.request().postDataJSON();
    await r.fulfill({ json: simulateFor(body.graph, body.trace_profile_id != null) });
  });
}
