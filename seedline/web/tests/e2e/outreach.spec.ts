import { test, expect } from './fixtures';

test('compose a campaign with live audience count and launch it', async ({ authed: page }) => {
  await page.goto('/#/outreach');
  await expect(page.getByRole('heading', { level: 1, name: 'Outreach' })).toBeVisible();
  await page.getByRole('heading', { level: 1, name: 'Outreach' }).click();
  await page.keyboard.press('n');
  await expect(page.getByLabel('Name')).toBeFocused();
  await page.getByLabel('Name').fill('Winter Balm Seeding');

  const count = page.waitForRequest((r) => r.url().endsWith('/campaigns/audience-preview') && (r.postDataJSON()?.tiers ?? []).includes('micro'));
  await page.getByRole('button', { name: /^Tier/ }).click();
  await page.getByLabel('micro', { exact: true }).check();
  await count;
  await page.keyboard.press('Escape');
  await expect(page.getByTestId('audience-count')).toHaveText('312 creators match');

  const tpl = page.getByLabel('Message template');
  await tpl.fill('Hey ');
  const preview = page.waitForRequest((r) => r.url().endsWith('/template-preview') && String(r.postDataJSON()?.template).includes('{{handle}}'));
  await page.getByRole('button', { name: '{{handle}}' }).click();
  await preview;
  await expect(page.getByTestId('template-preview')).toContainText('Hi Maya, want to try Hydra-Silk Serum 30ml?');

  const nextSample = page.waitForRequest((r) => r.url().endsWith('/template-preview') && r.postDataJSON()?.sample_index === 1);
  await page.getByRole('button', { name: /Next sample/ }).click();
  await nextSample;

  await page.getByLabel('Daily cap').fill('40');
  const create = page.waitForRequest((r) => r.url().endsWith('/api/v1/campaigns') && r.method() === 'POST');
  const launch = page.waitForRequest((r) => /\/campaigns\/\d+\/launch$/.test(r.url()));
  await page.getByRole('button', { name: /^Launch/ }).click();
  const body = (await create).postDataJSON();
  expect(body).toMatchObject({ name: 'Winter Balm Seeding', daily_cap: 40, template: 'Hey {{handle}}' });
  expect(body.audience.tiers).toEqual(['micro']);
  await launch;
  await expect(page.getByText(/^Launched .+\. \d+ invites queued today\.$/)).toBeVisible();
});

test('unknown template variable is flagged', async ({ authed: page }) => {
  await page.route('**/api/v1/campaigns/template-preview', (r) =>
    r.fulfill({ json: { rendered: 'Hi {{discount}}', creator: null, sample_index: 0, audience_count: 0, unknown_variables: ['discount'] } }),
  );
  await page.goto('/#/outreach');
  await page.getByRole('button', { name: /New campaign/ }).click();
  await page.getByLabel('Message template').fill('Hi {{discount}}');
  await expect(page.getByText("Template uses {{discount}}, which isn't a known variable.")).toBeVisible();
  await expect(page.getByRole('button', { name: /^Launch/ })).toHaveAttribute('aria-disabled', 'true');
});

test('outreach empty state copy', async ({ authed: page }) => {
  await page.route('**/api/v1/campaigns', (r) => (r.request().method() === 'GET' ? r.fulfill({ json: { items: [] } }) : r.continue()));
  await page.goto('/#/outreach');
  await expect(page.getByText('No campaigns yet. Pick an audience, write a message and launch your first outreach.')).toBeVisible();
});
