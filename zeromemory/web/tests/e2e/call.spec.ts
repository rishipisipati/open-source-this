import { test, expect } from '@playwright/test';
import { expectNoSeriousA11y, problem, seedLists, withSession } from './helpers';
import { AGENT_LINE, FakeCall } from './fakeCall';

test.beforeEach(async ({ page, context }) => {
  await withSession(context);
  await seedLists(page);
});

test('call, say, captions, barge-in, hang up: receipt shown, then gone', async ({ page }) => {
  const fake = await FakeCall.install(page, { bargeIn: true, chunks: 150 });
  await page.goto('/');
  await expect(page.getByRole('heading', { level: 1, name: 'Brother Null' })).toBeVisible();
  await expect(page.getByTestId('call-status')).toHaveText('Brother Null is waiting.');
  await expect(page.getByRole('radio', { name: /Brother Null/ })).toHaveAttribute('aria-checked', 'true');

  // 2 picks the second vessel while idle; 1 goes back.
  await page.keyboard.press('2');
  await expect(page.getByRole('heading', { level: 1, name: 'Sister Lethe' })).toBeVisible();
  await page.keyboard.press('1');

  await page.getByRole('button', { name: /Call Brother Null/ }).click();
  await expect(page.getByTestId('call-status')).toHaveText('Listening.');
  await expect(page.getByRole('button', { name: /Hang up and forget/ })).toBeFocused();
  await expect(page.getByRole('region', { name: 'Call in progress' })).toBeVisible();
  expect(fake.messages[0]).toEqual({ type: 'start', protocol: 1, turn_mode: 'auto' });
  expect(fake.url).toMatch(/\/api\/calls\/ws\?ticket=/);

  // Mic frames: PCM16 16 kHz, 20 ms = 640 bytes each.
  await expect.poll(() => fake.micFrameSizes.length).toBeGreaterThan(5);
  expect(new Set(fake.micFrameSizes)).toEqual(new Set([640]));

  // Mute stops the frames and tells the server.
  await page.keyboard.press('m');
  await expect(page.getByRole('button', { name: /Mute/ })).toHaveAttribute('aria-pressed', 'true');
  expect(fake.messages.at(-1)).toEqual({ type: 'mute' });
  const muted = fake.micFrameSizes.length;
  await page.waitForTimeout(300);
  expect(fake.micFrameSizes.length - muted).toBeLessThanOrEqual(2);
  await page.getByRole('button', { name: /Mute/ }).click();
  expect(fake.messages.at(-1)).toEqual({ type: 'unmute' });

  // Typed turn -> captions + speaking state + latency chip.
  await page.getByLabel('Type to the vessel').fill('What should I do with a restless mind?');
  await page.getByRole('button', { name: 'Say' }).click();
  expect(fake.messages.find((m) => m.type === 'say')).toEqual({ type: 'say', text: 'What should I do with a restless mind?' });
  const captions = page.getByTestId('captions');
  await expect(captions).toContainText('What should I do with a restless mind?');
  await expect(page.getByTestId('agent-caption')).toContainText(AGENT_LINE);
  await expect(page.getByTestId('call-status')).toContainText('Brother Null is speaking. You can interrupt.');
  await expect(page.getByTestId('latency')).toHaveText('Reply 0.84 s');
  await expect(page.getByRole('complementary', { name: 'This call' }).getByTestId('fact-turns')).toHaveText('1');
  await expectNoSeriousA11y(page, 'call active');

  // Barge-in: speak over the agent (typed). The server interrupts; stale audio of that utterance is dropped.
  await page.waitForTimeout(1100);
  await page.getByLabel('Type to the vessel').fill('Wait.');
  await page.getByRole('button', { name: 'Say' }).click();
  await expect(page.getByTestId('call-status')).toHaveText('Interrupted. Listening.');
  await expect(page.getByTestId('agent-caption').first()).toContainText('(interrupted)');
  // second reply (utterance 2) plays to the end and is acknowledged with `played`
  await expect.poll(() => fake.played(2), { timeout: 10_000 }).toBe(true);
  expect(fake.played(1)).toBe(false);
  await expect(page.getByTestId('call-status')).toHaveText('Listening.');

  // Hang up: captions cleared at once, receipt shown, then forgotten. (Pointer away: hover pauses the hold.)
  await page.mouse.move(2, 2);
  await page.keyboard.press('Escape');
  expect(fake.messages.at(-1)).toEqual({ type: 'hangup' });
  await expect(captions).toBeEmpty();
  const receipt = page.getByTestId('absolution');
  await expect(receipt.getByRole('heading', { name: 'Forgotten.' })).toBeVisible();
  await expect(receipt).toContainText('Brother Null has let go of this call.');
  await expect(receipt.getByText('04 m 38 s')).toBeVisible();
  await expect(receipt.getByText('3.2 MB')).toBeVisible();
  await expect(receipt.getByText('812 tokens')).toBeVisible();
  await expect(receipt).toContainText('Counts only. The server kept no words, no audio, no log.');
  await expect(page.getByRole('button', { name: /Call again/ })).toBeVisible();
  await expect(receipt).toHaveCount(0, { timeout: 12_000 });
  await expect(page.getByRole('button', { name: /Call again/ })).toBeFocused();
  await expect(page.getByTestId('call-status')).toHaveText('Brother Null is waiting.');
  await expect(captions).toBeEmpty();
  expect(fake.closed).toBe(true);
  // After the call, picking another vessel takes effect at once (heading, status, selection).
  await page.getByRole('radio', { name: /Sister Lethe/ }).click();
  await expect(page.getByRole('radio', { name: /Sister Lethe/ })).toHaveAttribute('aria-checked', 'true');
  await expect(page.getByRole('heading', { level: 1, name: 'Sister Lethe' })).toBeVisible();
  await expect(page.getByTestId('call-status')).toHaveText('Sister Lethe is waiting.');
});

test('idle timeout and a dropped line show their copy', async ({ page }) => {
  const fake = await FakeCall.install(page, { receipt: { reason: 'idle_timeout', turns: 0 } });
  await page.goto('/');
  await expect(page.getByRole('button', { name: /Call Brother Null/ })).toBeVisible();
  await page.keyboard.press('Enter');
  await expect(page.getByTestId('call-status')).toHaveText('Listening.');
  fake.send({ type: 'state', state: 'wiping', at_ms: 300000 });
  await expect(page.getByTestId('call-status')).toHaveText('Wiping this call.');
  fake.send({ type: 'wiped', reason: 'idle_timeout', duration_ms: 300000, turns: 0, audio_bytes_zeroed: 0, context_tokens_dropped: 10, model_cache: 'sim' });
  await expect(page.getByRole('heading', { name: 'Hung up for you.' })).toBeVisible();
  await expect(page.getByText('No one spoke for 5 minutes.')).toBeVisible();
  await page.keyboard.press('Escape'); // skip to the hold
  await expect(page.getByText('no model (sim)')).toBeVisible();

  const fake2 = await FakeCall.install(page);
  await page.getByRole('button', { name: /Call again/ }).click();
  await expect(page.getByTestId('call-status')).toHaveText('Listening.');
  fake2.drop();
  await expect(page.getByRole('heading', { name: 'The line went quiet.' })).toBeVisible();
  await expect(page.getByText('The connection ended. The server wiped the call anyway.', { exact: true })).toBeVisible();
});

test('call errors: another call open, microphone blocked', async ({ page }) => {
  await page.route('**/api/calls/tickets', (r) => r.fulfill({ ...problem(409, 'You already have a call open.'), body: JSON.stringify({ type: 'https://example.com/problems/call-active', title: 'Conflict', status: 409 }) }));
  await page.goto('/');
  await page.getByRole('button', { name: /Call Brother Null/ }).click();
  await expect(page.getByRole('alert')).toContainText('A call is already open in another tab.');
  await expect(page.getByRole('alert')).toContainText('Close it, or hang up there, then call again.');
  await expectNoSeriousA11y(page, 'call error');

  await page.addInitScript(() => {
    navigator.mediaDevices.getUserMedia = () => Promise.reject(new DOMException('denied', 'NotAllowedError'));
  });
  await page.reload();
  await page.getByRole('button', { name: /Call Brother Null/ }).click();
  await expect(page.getByRole('alert')).toContainText('Microphone blocked.');
  await expect(page.getByRole('alert')).toContainText('Allow the microphone for this site in your browser settings, then call again.');
});

test('no vessels: empty state leads to the Personas drawer', async ({ page }) => {
  await page.route('**/api/personas', (r) => (r.request().method() === 'GET' ? r.fulfill({ json: { items: [] } }) : r.fallback()));
  await page.goto('/');
  await expect(page.getByText('No vessels yet')).toBeVisible();
  await expect(page.getByText('Create a persona to have someone to talk to.')).toBeVisible();
  await page.getByRole('button', { name: 'Create a vessel' }).click();
  await expect(page).toHaveURL(/\/personas/);
  await expect(page.getByRole('dialog', { name: 'New vessel' })).toBeVisible();
});

test('leaving the Call screen mid-call hangs up and releases the socket', async ({ page }) => {
  const fake = await FakeCall.install(page);
  await page.goto('/');
  await expect(page.getByRole('button', { name: /Call Brother Null/ })).toBeVisible();
  await page.keyboard.press('Enter');
  await expect(page.getByTestId('call-status')).toHaveText('Listening.');
  await page.getByRole('link', { name: 'The Vow' }).click();
  await expect(page.getByRole('heading', { level: 1, name: 'The Vow' })).toBeVisible();
  await expect.poll(() => fake.messages.some((m) => m.type === 'hangup')).toBe(true);
  await expect.poll(() => fake.closed).toBe(true);
});

test('reduced motion: the receipt appears at once, with every row', async ({ page }) => {
  await page.emulateMedia({ reducedMotion: 'reduce' });
  await FakeCall.install(page);
  await page.goto('/');
  await expect(page.getByRole('button', { name: /Call Brother Null/ })).toBeVisible();
  await page.keyboard.press('Enter');
  await expect(page.getByTestId('call-status')).toHaveText('Listening.');
  await page.mouse.move(2, 2);
  await page.getByRole('button', { name: /Hang up and forget/ }).click();
  const receipt = page.getByTestId('absolution');
  await expect(receipt.getByRole('heading', { name: 'Forgotten.' })).toBeVisible({ timeout: 1000 });
  await expect(receipt.getByText('Model cache unloaded', { exact: true })).toBeVisible({ timeout: 1000 });
  await expect(receipt.getByRole('heading', { name: 'Forgotten.' })).toBeFocused();
  await expect(page.getByRole('status').filter({ hasText: 'Forgotten. Call lasted 4 minutes 38 seconds, 0 turns, 3.2 megabytes of audio zeroed, 812 context tokens dropped, model cache unloaded.' })).toBeAttached();
});
