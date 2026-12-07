import { test, expect } from './fixtures';

test('test detail shows proof: history, evidence pair, failure groups', async ({ authed: page }) => {
  await page.goto('/tests/88');
  await expect(page.getByRole('img', { name: /^Last 2 runs:/ })).toBeVisible();
  const card = page.getByRole('article', { name: /Evidence on commit 9d03e7b/ });
  await expect(card).toContainText('Same commit, different result.');
  await page.getByRole('button', { name: /Timeout <num>ms exceeded/ }).click();
  await expect(page.getByText('at CouponPage.waitTotal')).toBeVisible();
  await card.getByRole('button', { name: 'Open run' }).first().click();
  await expect(page.getByRole('dialog')).toContainText('Run 9d03e7b');
});

test('quarantine a test with owner, reason and expiry', async ({ authed: page }) => {
  // Same test as the mock example, but not quarantined yet (static body: no live fetch inside the route).
  const mock = await (
    await page.request.get('http://127.0.0.1:4010/api/v1/projects/acme-monorepo/tests/88', {
      headers: { Cookie: 'heisen_session=e2e' },
    })
  ).json();
  await page.route(/\/api\/v1\/projects\/[^/]+\/tests\/88(\?.*)?$/, (r) =>
    r.request().method() === 'GET' ? r.fulfill({ json: { ...mock, quarantine: null } }) : r.fallback(),
  );
  await page.goto('/tests/88');
  await expect(page.getByText('Not quarantined. Failures block merges.')).toBeVisible();
  await page.keyboard.press('q');
  const drawer = page.getByRole('dialog', { name: /Quarantine applies coupon/ });
  await expect(drawer.getByLabel('Owner')).toHaveValue('maya');
  await drawer.getByLabel('Owner').fill('');
  await drawer.getByRole('button', { name: 'Quarantine' }).click();
  await expect(drawer.getByText('Owner is required.')).toBeVisible();
  await expect(drawer.getByText('Reason is required.')).toBeVisible();
  await drawer.getByLabel('Owner').fill('maya');
  await drawer.getByLabel('Reason').fill('Timing-dependent; waits on cart debounce.');
  await drawer.getByRole('button', { name: '30d' }).click();
  const post = page.waitForRequest((r) => r.url().endsWith('/quarantines') && r.method() === 'POST');
  await drawer.getByRole('button', { name: 'Quarantine' }).click();
  const body = (await post).postDataJSON();
  expect(body).toMatchObject({
    test_ids: [88],
    owner: 'maya',
    reason: 'Timing-dependent; waits on cart debounce.',
  });
  await expect(
    page.getByRole('status').filter({ hasText: /^Quarantined applies coupon after cart refresh until/ }),
  ).toBeVisible();
});

test('release asks for confirmation and offers undo', async ({ authed: page }) => {
  await page.goto('/tests/88');
  await page.getByRole('button', { name: 'Release' }).click();
  const modal = page.getByRole('alertdialog', { name: 'Release from quarantine?' });
  await expect(modal).toContainText('This test will block merges again.');
  await modal.getByRole('button', { name: 'Release' }).click();
  const toast = page.getByRole('status').filter({ hasText: 'Released applies coupon after cart refresh.' });
  await expect(toast).toBeVisible();
  await expect(toast.getByRole('button', { name: 'Undo' })).toBeVisible();
});

test('extend opens the drawer with e', async ({ authed: page }) => {
  await page.goto('/tests/88');
  await expect(page.getByRole('heading', { level: 1 })).toBeVisible();
  await page.keyboard.press('e');
  const drawer = page.getByRole('dialog', { name: /Extend/ });
  await drawer.getByRole('button', { name: '+7d' }).click();
  await drawer.getByRole('button', { name: 'Extend' }).click();
  await expect(page.getByRole('status').filter({ hasText: /^Extended until/ })).toBeVisible();
});

test('owner can be changed', async ({ authed: page }) => {
  await page.goto('/tests/88');
  const owner = page.getByRole('combobox', { name: 'Owner' });
  await owner.fill('payments-team');
  const patch = page.waitForRequest((r) => r.method() === 'PATCH');
  await owner.press('Enter');
  expect((await patch).postDataJSON()).toEqual({ owner: 'payments-team' });
  await expect(page.getByRole('status').filter({ hasText: 'Owner set to payments-team.' })).toBeVisible();
});
