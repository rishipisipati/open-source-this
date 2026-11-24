import { test, expect } from '@playwright/test';
import { withSession } from './helpers';

test.beforeEach(async ({ context }) => {
  await withSession(context);
});

test('engines: status cards, mode switch, latency probe', async ({ page }) => {
  await page.goto('/engines');
  await expect(page.getByRole('heading', { level: 1, name: 'Engines' })).toBeVisible();
  await expect(page.getByRole('radio', { name: 'Local' })).toHaveAttribute('aria-checked', 'true');
  await expect(page.getByText('llama3.1:8b')).toBeVisible();
  const put = page.waitForRequest((r) => r.url().endsWith('/api/engines/mode') && r.method() === 'PUT');
  // After switching, the server reports sim.
  await page.route('**/api/engines', async (r) => {
    const res = await r.fetch();
    const json = await res.json();
    await r.fulfill({ json: { ...json, mode: 'sim', selectable_models: ['sim'] } });
  });
  await page.getByRole('radio', { name: 'Sim' }).click();
  expect((await put).postDataJSON()).toEqual({ mode: 'sim' });
  await expect(page.getByTestId('sim-banner')).toHaveText('Sim mode. Replies are scripted and no models are used.');
  await expect(page.getByTestId('mode-chip')).toContainText('Sim · no models');

  await page.keyboard.press('p');
  await expect(page.getByTestId('probe-result')).toContainText('First audio in 0.84 s');
  await expect(page.getByTestId('probe-result')).toContainText('0.43 s');
});

test('engines: unreachable Ollama and empty models', async ({ page }) => {
  await page.route('**/api/engines', async (r) => {
    const res = await r.fetch();
    const json = await res.json();
    await r.fulfill({ json: { ...json, ollama: { ...json.ollama, reachable: false, models: [], error: 'connection refused' } } });
  });
  await page.goto('/engines');
  await expect(page.getByText('Ollama is not answering at http://localhost:11434. Start it, then refresh.')).toBeVisible();
});

test('the vow renders evidence and refreshes', async ({ page }) => {
  await page.goto('/vow');
  await expect(page.getByRole('heading', { level: 1, name: 'The Vow' })).toBeVisible();
  await expect(page.getByText('This server keeps no memory of your calls. Here is the evidence.')).toBeVisible();
  await expect(page.getByRole('heading', { name: 'Right now' })).toBeVisible();
  await expect(page.getByTestId('active-calls')).toHaveText('1');
  await expect(page.getByText('Matches the allowlist. No table can hold a conversation.')).toBeVisible();
  await expect(page.getByText('Event counts only. No utterances, no audio, no names of what was said.')).toBeVisible();
  await expect(page.getByTestId('wipes')).toHaveText('12');
  await page.keyboard.press('r');
  await expect(page.getByText('Updated')).toBeVisible();

  await page.route('**/api/vow', async (r) => {
    const res = await r.fetch();
    const json = await res.json();
    await r.fulfill({ json: { ...json, active_calls: 0, calls: [] } });
  });
  await expect(page.getByText('No call is open. The server holds nothing.')).toBeVisible({ timeout: 5000 });
});
