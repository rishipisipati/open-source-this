import { expect, IDS, test } from './fixtures';

test('class overview: distribution, filter, search, keyboard to student', async ({ authed: page }) => {
  await page.goto('/classes');
  await expect(page).toHaveURL(new RegExp(`/classes/${IDS.classId}`));
  const bar = page.getByRole('group', { name: 'Tier distribution' });
  await expect(bar.getByRole('button')).toHaveCount(5);
  await expect(page.getByTestId('window-status')).toContainText('23 of 24');
  const grid = page.getByRole('grid', { name: /Roster/ });
  await expect(grid.locator('tbody tr')).toHaveCount(1);
  await expect(grid.locator('tbody tr').first()).toContainText('Maya Okafor');

  // 1-4 toggles tier filters
  await page.keyboard.press('1');
  await expect(bar.getByRole('button', { name: /^On Track/ })).toHaveAttribute('aria-pressed', 'true');
  await expect(page.getByText('No students in On Track this window.')).toBeVisible();
  await page.keyboard.press('1');
  await page.keyboard.press('3');
  await expect(grid.locator('tbody tr')).toHaveCount(1);
  await page.getByRole('button', { name: 'Clear filter' }).first().click();

  // search
  await page.keyboard.press('/');
  await expect(page.getByPlaceholder('Search students')).toBeFocused();
  await page.keyboard.type('zzz');
  await expect(page.getByText('No students match “zzz”.')).toBeVisible();
  await page.getByPlaceholder('Search students').fill('');

  // j / Enter opens the student
  await page.locator('body').click({ position: { x: 5, y: 890 } });
  await page.keyboard.press('j');
  await expect(grid.locator('tbody tr').first()).toBeFocused();
  await page.keyboard.press('Enter');
  await expect(page).toHaveURL(new RegExp(`/students/${IDS.studentId}`));
  await expect(page.getByRole('heading', { level: 1, name: 'Maya Okafor' })).toBeVisible();
});

test('class overview error state', async ({ authed: page }) => {
  await page.route('**/overview*', (r) => r.fulfill({ status: 500, body: '' }));
  await page.goto(`/classes/${IDS.classId}`);
  await expect(page.getByRole('alert')).toContainText('Could not load Room 204. Try again.');
  await expect(page.getByRole('button', { name: 'Try again' })).toBeVisible();
});

test('student: chart, decision card, goal, intervention, history', async ({ authed: page }) => {
  await page.goto(`/students/${IDS.studentId}`);
  await expect(page.getByRole('heading', { level: 1, name: 'Maya Okafor' })).toBeVisible();
  const chart = page.getByRole('group', { name: /Growth chart/ });
  await expect(chart).toBeVisible();
  await chart.focus();
  await page.keyboard.press('ArrowRight');
  await expect(page.locator('[aria-live="polite"]').filter({ hasText: 'Probe, CS 455' })).toHaveCount(1);
  await page.getByRole('button', { name: 'Show as table' }).click();
  await expect(page.getByRole('table').filter({ has: page.getByText('Growth chart data') })).toBeVisible();

  await expect(page.getByRole('status').filter({ hasText: 'Not enough data yet' })).toBeVisible();
  await expect(page.getByText('Needs 6 probes for a trend. 1 so far.')).toBeVisible();
  await expect(page.getByText('Number Talks, since Jan 18')).toBeVisible();
  await expect(page.getByRole('link', { name: 'Replay trace' })).toHaveAttribute('href', /\/results\//);

  // goal editor
  await page.getByLabel('Target CS').fill('520');
  await expect(page.getByText(/CS per week/)).toBeVisible();
  const put = page.waitForRequest((r) => r.url().includes('/goal') && r.method() === 'PUT');
  await page.getByRole('button', { name: 'Save goal' }).click();
  expect((await put).postDataJSON()).toMatchObject({ target_cs: 520, end_date: '2027-05-14' });
  await expect(page.getByText('Goal saved.')).toBeVisible();
  await page.getByRole('button', { name: 'Dismiss' }).click();

  // stop intervention (confirm modal)
  await page.getByRole('button', { name: 'Stop intervention' }).click();
  const dlg = page.getByRole('alertdialog', { name: 'Stop intervention' });
  await expect(dlg).toBeVisible();
  await dlg.getByRole('button', { name: 'Stop intervention' }).click();
  await expect(page.getByText('Intervention stopped.')).toBeVisible();

  // p starts a probe
  await page.keyboard.press('p');
  await expect(page).toHaveURL(/\/test\/new\?student=.*kind=probe/);
  await expect(page.getByRole('heading', { name: 'Ready, Maya?' })).toBeVisible();
});
