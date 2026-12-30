// Core flows on the real wasm sample.
import { expect, test } from '@playwright/test';
import { SCREEN_NAMES, closePrompts, loadSample, nav } from './helpers';

test.beforeEach(async ({ page }) => {
  const csp: string[] = [];
  page.on('console', (m) => {
    if (/Content Security Policy|Refused to/i.test(m.text())) csp.push(m.text());
  });
  page.on('pageerror', (e) => csp.push(`pageerror: ${e.message}`));
  (page as unknown as { __csp: string[] }).__csp = csp;
});
test.afterEach(async ({ page }) => {
  expect((page as unknown as { __csp: string[] }).__csp, 'CSP violations or page errors').toEqual([]);
});

test('sample -> Your tells -> expand findings by keyboard', async ({ page }) => {
  await loadSample(page);
  await closePrompts(page);
  await expect(page.getByText('Sample data about a fictional person, Ines Duarte.')).toBeVisible();
  const findings = page.locator('button[data-finding]');
  const n = await findings.count();
  expect(n).toBeGreaterThanOrEqual(5);
  expect(n).toBeLessThanOrEqual(8);
  await expect(findings.nth(0)).toHaveAttribute('aria-expanded', 'true');
  await findings.nth(0).focus();
  await page.keyboard.press('j');
  await expect(findings.nth(1)).toBeFocused();
  await page.keyboard.press('Enter');
  await expect(findings.nth(1)).toHaveAttribute('aria-expanded', 'true');
  await expect(findings.nth(0)).toHaveAttribute('aria-expanded', 'false');
  const detail = page.locator(`#${await findings.nth(1).getAttribute('aria-controls')}`);
  await expect(detail.getByText('Sample', { exact: true })).toBeVisible();
  await expect(detail.getByText('Dates', { exact: true })).toBeVisible();
  await expect(detail.getByText('Counted as', { exact: true })).toBeVisible();
  await page.keyboard.press('k');
  await expect(findings.nth(0)).toBeFocused();
  await page.keyboard.press('Escape');
  await expect(findings.nth(1)).toHaveAttribute('aria-expanded', 'false');
  // Every finding links to What's in here.
  await findings.nth(0).click();
  await page.locator(`#${await findings.nth(0).getAttribute('aria-controls')}`).getByRole('button', { name: /files$/ }).click();
  await expect(page.getByRole('heading', { level: 1, name: "What's in here" })).toBeFocused();
  // The title never carries names or values.
  await expect(page).toHaveTitle('Tells');
});

test('every screen renders real content from the sample', async ({ page }) => {
  await loadSample(page);
  await closePrompts(page);
  const expectations: Record<string, RegExp> = {
    'Your tells': /You usually text/,
    Rhythm: /Late nights by year/,
    People: /Maya Okafor/,
    'Where you talk': /Same person on two apps\?/,
    'According to Meta': /Meta lists \d+ interests for you/,
    Watching: /For every \d+ things you viewed/,
    'Your voice': /Your typical message is \d+ characters/,
    "What's in here": /Files read: \d+/,
    'Call it': /Question 1 of \d+/,
  };
  for (const s of SCREEN_NAMES) {
    await nav(page, s);
    await expect(page.locator('main')).toContainText(expectations[s]!);
  }
});

test('Which one is you? answers a WhatsApp chat', async ({ page }) => {
  await loadSample(page);
  const dlg = page.getByRole('dialog', { name: 'Which one is you?' });
  await expect(dlg).toBeVisible();
  const label = await dlg.locator('bdi').first().textContent();
  await dlg.getByRole('radio', { name: /Ines Duarte/ }).check();
  await dlg.getByRole('button', { name: "That's me" }).click();
  await expect(dlg.locator('bdi').first()).not.toHaveText(label ?? '');
  await dlg.getByRole('button', { name: 'Skip this chat' }).click();
  await dlg.getByRole('radio', { name: /Ines Duarte/ }).check();
  await dlg.getByRole('button', { name: "That's me" }).click();
  await expect(dlg).toHaveCount(0);
});

test('Hide names swaps every name, including in the prompt', async ({ page }) => {
  await loadSample(page);
  await closePrompts(page);
  await nav(page, 'People');
  await expect(page.locator('main')).toContainText('Maya Okafor');
  await page.getByRole('switch', { name: 'Hide names' }).click();
  await expect(page.getByRole('switch', { name: 'Hide names' })).toHaveAttribute('aria-checked', 'true');
  await expect(page.locator('main')).not.toContainText('Maya Okafor');
  await expect(page.locator('main')).not.toContainText('Theo');
  await nav(page, "What's in here");
  await page.getByRole('button', { name: 'Which one is you?' }).click();
  const dlg = page.getByRole('dialog', { name: 'Which one is you?' });
  await expect(dlg).toContainText('Names are hidden. Turn off Hide names to see real names.');
  await expect(dlg).not.toContainText('Ines Duarte');
});

test('people drawer opens, shows figures and returns focus', async ({ page }) => {
  await loadSample(page);
  await closePrompts(page);
  await nav(page, 'People');
  const row = page.locator('button[data-person]').first();
  const name = (await row.textContent())!.trim();
  await row.click();
  const drawer = page.getByRole('dialog', { name });
  await expect(drawer).toBeVisible();
  await expect(drawer).toContainText('Who starts');
  await expect(drawer).toContainText('Median reply time');
  await page.keyboard.press('Escape');
  await expect(drawer).toHaveCount(0);
  await expect(row).toBeFocused();
});

test('confirming a cross-app match merges only on confirm', async ({ page }) => {
  await loadSample(page);
  await closePrompts(page);
  await nav(page, 'Where you talk');
  const item = page.locator('li', { hasText: 'Alex Rivera on Messenger' }).first();
  await expect(item).toBeVisible();
  await item.getByRole('button', { name: 'Confirm' }).click();
  await expect(page.locator('main')).toContainText(/Alex Rivera \(Messenger\) and Alex Rivera \(WhatsApp\): same person/);
  await nav(page, 'People');
  await page.locator('button[data-person]', { hasText: 'Alex Rivera' }).first().click();
  await expect(page.getByRole('dialog', { name: 'Alex Rivera' }).getByRole('button', { name: 'Undo match' })).toBeVisible();
});

test('timezone change recounts in the chosen zone', async ({ page }) => {
  await loadSample(page);
  await closePrompts(page);
  await nav(page, 'Rhythm');
  const readout = page.locator('p[aria-live="polite"]').filter({ hasText: /actions?$/ });
  const before = await readout.textContent();
  await page.getByRole('button', { name: /^Timezone:/ }).click();
  const dlg = page.getByRole('dialog', { name: 'Timezone' });
  await dlg.getByLabel('Search timezones').fill('Tokyo');
  await dlg.getByLabel('Timezone', { exact: true }).selectOption('Asia/Tokyo');
  await dlg.getByRole('button', { name: 'Use timezone' }).click();
  await expect(page.getByRole('button', { name: 'Timezone: Asia/Tokyo' })).toBeVisible();
  await expect(readout).not.toHaveText(before ?? '');
});

test('Call it: guess, reveal, next; nothing saved', async ({ page }) => {
  await loadSample(page);
  await closePrompts(page);
  await nav(page, 'Call it');
  await expect(page.getByText(/Question 1 of/)).toBeVisible();
  await page.getByRole('radio').first().focus();
  await page.keyboard.press('2');
  await expect(page.getByRole('radio').nth(1)).toBeChecked();
  await page.locator('main').getByRole('button', { name: 'Call it' }).click();
  await expect(page.getByText(/^(You called it\.|Not this time\.)/)).toBeVisible();
  await page.getByRole('button', { name: 'Next question' }).click();
  await expect(page.getByText(/Question 2 of/)).toBeVisible();
  const stored = await page.evaluate(() => localStorage.length + sessionStorage.length);
  expect(stored).toBe(0);
});

test('380 px: no page-level horizontal scroll on any screen', async ({ page }) => {
  await page.setViewportSize({ width: 380, height: 800 });
  await loadSample(page);
  await closePrompts(page);
  for (const s of SCREEN_NAMES) {
    await nav(page, s);
    const over = await page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth);
    expect(over, `${s} overflows`).toBeLessThanOrEqual(0);
  }
});

test('cancel during import keeps nothing', async ({ page }) => {
  await page.goto('/');
  await page.getByRole('button', { name: 'Try it with sample data' }).click();
  const dlg = page.getByRole('dialog', { name: 'Reading your files' });
  await expect(dlg).toBeVisible();
  await dlg.getByRole('button', { name: 'Cancel' }).click();
  await expect(page.getByText('Import cancelled. Nothing was kept.')).toBeVisible();
  await expect(page.getByRole('heading', { level: 1, name: /See your own habits/ })).toBeVisible();
  await expect.poll(() => page.workers().length).toBe(0);
});
