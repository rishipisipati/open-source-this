import { expect, test } from './fixtures';

test('settings: tier cut live preview is debounced, save shows the toast', async ({ authed: page }) => {
  await page.goto('/settings');
  await expect(page.getByRole('heading', { level: 1, name: 'Settings' })).toBeVisible();
  await expect(page.getByRole('tab', { name: 'Windows' })).toHaveAttribute('aria-selected', 'true');
  await page.getByRole('tab', { name: 'Windows' }).focus();
  await page.keyboard.press('ArrowRight');
  await expect(page.getByRole('tab', { name: 'Tier cuts' })).toHaveAttribute('aria-selected', 'true');

  let previews = 0;
  page.on('request', (r) => {
    if (r.url().includes('/tier-cuts/preview')) previews++;
  });
  const input = page.getByLabel('Grade 3 Winter: On Track minimum percentile');
  await input.fill('4');
  await input.press('End');
  await input.pressSequentially('5');
  await expect(page.getByTestId('cut-preview')).toContainText('If saved: 9 students move tier (4 up, 5 down)');
  expect(previews).toBe(1);
  await expect(page.getByTestId('cut-preview').getByRole('row')).toHaveCount(3);

  // order validation
  await input.fill('20');
  await expect(page.getByRole('alert').filter({ hasText: 'Cut scores must be in order: On Track ≥ Watch ≥ Support.' })).toBeVisible();
  await input.fill('45');

  await expect(page.getByRole('region', { name: 'Save changes' })).toContainText('Unsaved changes');
  const put = page.waitForRequest((r) => r.url().endsWith('/api/v1/settings') && r.method() === 'PUT');
  await page.keyboard.press('Control+s');
  const body = (await put).postDataJSON();
  expect(body.version).toBe(7);
  expect(body.tier_cuts[0]).toMatchObject({ grade: 3, season: 'winter', on_track_min: 45 });
  await expect(page.getByText('Settings saved. Tiers are recalculated.')).toBeVisible();
});

test('settings: decision rule sentence and discard', async ({ authed: page }) => {
  await page.goto('/settings');
  await page.getByRole('tab', { name: 'Decision rule' }).click();
  await expect(page.getByText(/If the last 4 probes are all below the aim line/)).toBeVisible();
  await page.getByLabel('Consecutive points').fill('5');
  await expect(page.getByText(/If the last 5 probes are all below the aim line/)).toBeVisible();
  await page.locator('h1').click();
  await page.keyboard.press('Escape');
  await page.getByRole('alertdialog', { name: 'Discard changes' }).getByRole('button', { name: 'Discard changes' }).click();
  await expect(page.getByLabel('Consecutive points')).toHaveValue('4');
});

test('settings: teachers get read-only inputs', async ({ authed: page }) => {
  await page.route('**/api/v1/settings', async (r) => {
    const res = await r.fetch();
    await r.fulfill({ response: res, json: { ...(await res.json()), editable: false } });
  });
  await page.goto('/settings');
  await expect(page.getByText('Only admins can change these.')).toBeVisible();
  await expect(page.getByLabel('Name')).toHaveAttribute('readonly', '');
  await expect(page.getByRole('button', { name: 'Restore defaults' })).toHaveCount(0);
});

test('settings: save failure banner', async ({ authed: page }) => {
  await page.route('**/api/v1/settings', (r) =>
    r.request().method() === 'PUT'
      ? r.fulfill({ status: 422, contentType: 'application/problem+json', body: JSON.stringify({ type: 'urn:cairn:problem:validation', title: 'x', status: 422, errors: { 'windows[0].start_date': ['Overlaps Winter.'] } }) })
      : r.fallback(),
  );
  await page.goto('/settings');
  await page.getByLabel('Name').fill('Spring term');
  await page.getByRole('button', { name: /^Save/ }).click();
  await expect(page.getByRole('alert').filter({ hasText: 'Could not save settings. Nothing was changed.' })).toBeVisible();
  await expect(page.getByText('Overlaps Winter.')).toBeVisible();
});
