import { test, expect } from '@playwright/test';
import { expectNoSeriousA11y, withSession, curvePixels, preferStatus, fakePublicEval, withProfile, SLUG } from './helpers';

const PUBLIC_EVAL = `/api/public/graphs/${SLUG}/evaluate`;

test('shared view is read-only with live sliders, no session needed', async ({ page }) => {
  await fakePublicEval(page);
  await page.goto(`/s/${SLUG}`);
  await expect(page.getByRole('heading', { level: 1, name: 'Sine transformations' })).toBeVisible();
  await expect(page.getByTestId('readonly-chip')).toHaveText('Read-only. Your changes are not saved.');
  await expect(page.getByTestId('expr-text')).toHaveText(['a = 2', 'y = a sin(x)']);
  await expect(page.getByRole('textbox')).toHaveCount(0);
  await expect(page.getByRole('button', { name: 'Make a copy' })).toHaveCount(0);
  // plain view profile: no profile chip, no add-row affordance
  await expect(page.getByTestId('profile-chip')).toHaveCount(0);
  await expect(page.getByRole('button', { name: 'Add expression' })).toHaveCount(0);
  await expect.poll(() => curvePixels(page)).toBeGreaterThan(200);
  // sliders work locally and never save
  let writes = 0;
  page.on('request', (r) => {
    if (r.method() !== 'GET' && !r.url().endsWith(PUBLIC_EVAL)) writes++;
    if (r.url().endsWith('/api/evaluate')) writes++; // the private engine endpoint must not be used here
  });
  const ev = page.waitForRequest((r) => r.url().endsWith(PUBLIC_EVAL) && r.postDataJSON().expressions[0].text === 'a = 2.1');
  await page.getByRole('slider', { name: 'Slider a' }).focus();
  await page.keyboard.press('ArrowRight');
  await ev;
  expect(writes).toBe(0);
  await expectNoSeriousA11y(page, 'shared');
});

test('explore profile: chip, locked rows and the viewer\'s own unsaved rows', async ({ page }) => {
  await withProfile(page, { mode: 'explore', disabled: ['regressions', 'points_of_interest'] });
  const seen = await fakePublicEval(page);
  let writes = 0;
  page.on('request', (r) => {
    if (r.method() !== 'GET' && !r.url().endsWith(PUBLIC_EVAL)) writes++;
  });
  await page.goto(`/s/${SLUG}`);
  const chip = page.getByTestId('profile-chip');
  await expect(chip).toHaveText('Assessment profile: Explore · Regressions off · Points of interest off');
  await chip.click();
  await expect(page.getByRole('region', { name: 'Assessment profile details' })).toContainText('Regressions, Points of interest');
  await page.keyboard.press('Escape');
  await expect(chip).toHaveAttribute('aria-expanded', 'false');
  await expect(chip).toBeFocused();

  // author rows stay read-only, the viewer gets an editable row of their own
  await expect(page.getByTestId('expr-text')).toHaveCount(2);
  await page.getByRole('button', { name: 'Add expression' }).click();
  const mine = page.getByRole('textbox', { name: 'Expression 3' });
  await expect(mine).toBeFocused();
  await expect(page.getByRole('heading', { name: 'Yours · not saved' })).toBeVisible();
  await mine.fill('y = x + 1');
  await expect.poll(() => seen.some((b) => b.expressions.some((e) => e.text === 'y = x + 1'))).toBe(true);
  await page.keyboard.press('Enter');
  const reg = page.getByRole('textbox', { name: 'Expression 4' });
  await expect(reg).toBeFocused();
  await reg.fill('y1 ~ m x1 + b');
  // a disabled feature is a calm locked state, not a red syntax error
  const row = page.locator('[data-testid="expr-row"][data-locked="true"]');
  await expect(row.getByTestId('locked-note')).toHaveText('Regressions are turned off for this link.');
  await expect(reg).not.toHaveAttribute('aria-invalid', /.+/);
  await expect(page.getByRole('alert')).toHaveCount(0);
  await expectNoSeriousA11y(page, 'shared explore');
  expect(writes).toBe(0);
  // nothing is saved: a reload starts from the author's rows only
  await page.reload();
  await expect(page.getByTestId('expr-text')).toHaveCount(2);
  await expect(page.getByRole('textbox')).toHaveCount(0);
});

test('signed in: Make a copy creates a graph and opens it', async ({ page, context }) => {
  await withSession(context);
  await page.goto(`/s/${SLUG}`);
  const post = page.waitForRequest((r) => r.url().endsWith('/api/graphs') && r.method() === 'POST');
  await page.getByRole('button', { name: 'Make a copy' }).click();
  const body = (await post).postDataJSON();
  expect(body.title).toBe('Copy of Sine transformations');
  expect(body.state.expressions).toHaveLength(2);
  await expect(page).toHaveURL(/\/g\/13$/);
});

test('a link that is not shared shows the 404 copy', async ({ page }) => {
  await preferStatus(page, '**/api/public/graphs/**', 404);
  await page.goto(`/s/${SLUG}`);
  await expect(page.getByText('This link is not shared')).toBeVisible();
  await expect(page.getByText('The owner may have turned sharing off.')).toBeVisible();
});

test('embed renders chrome-less inside an iframe with the credit link', async ({ page }) => {
  await fakePublicEval(page);
  await page.goto('/sign-in'); // same-origin page to host the iframe
  await page.setContent(`<!doctype html><title>host</title><iframe title="Embedded graph" src="http://localhost:5173/embed/${SLUG}?theme=dark" width="800" height="500" style="border:0"></iframe>`);
  const frame = page.frameLocator('iframe');
  await expect(frame.getByRole('application', { name: 'Graph canvas: Sine transformations' })).toBeVisible({ timeout: 15_000 });
  await expect(frame.getByRole('banner')).toHaveCount(0);
  const credit = frame.getByTestId('credit');
  await expect(credit).toHaveText('Made with Locus');
  await expect(credit).toHaveAttribute('target', '_blank');
  await expect(credit).toHaveAttribute('rel', /noopener/);
  await expect(frame.locator('html')).toHaveAttribute('data-theme', 'dark');
  await expect(frame.getByRole('slider', { name: 'Slider a' })).toBeVisible();
  await frame.getByRole('button', { name: 'Expressions' }).click();
  await expect(frame.getByTestId('expr-text')).toHaveCount(2);
});

test('embed shows the profile chip and lets explore viewers add rows', async ({ page }) => {
  await withProfile(page, { mode: 'explore', disabled: ['tables'] });
  const seen = await fakePublicEval(page);
  await page.goto(`/embed/${SLUG}`);
  await expect(page.getByTestId('profile-chip')).toHaveText('Assessment profile: Explore · Tables off');
  await expect(page.getByRole('slider', { name: 'Slider a' })).toBeVisible();
  await page.getByRole('button', { name: 'Expressions' }).click();
  await page.getByRole('button', { name: 'Add expression' }).click();
  await page.getByRole('textbox', { name: 'Expression 3' }).fill('y = 2');
  await expect.poll(() => seen.some((b) => b.expressions.length === 3 && b.expressions[2]?.text === 'y = 2')).toBe(true);
  await expectNoSeriousA11y(page, 'embed explore');
});

test('embed error keeps the credit link', async ({ page }) => {
  await preferStatus(page, '**/api/public/graphs/**', 404);
  await page.goto(`/embed/${SLUG}`);
  await expect(page.getByText('This graph is not available')).toBeVisible();
  await expect(page.getByRole('link', { name: 'Made with Locus' })).toBeVisible();
  await expectNoSeriousA11y(page, 'embed error');
});
