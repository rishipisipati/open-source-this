import { test, expect } from '@playwright/test';
import { asTeacher, expectNoSeriousA11y, json, withSession } from './helpers';

const LIST = {
  workspaces: [
    { id: 2, code: 'two_step', name: 'Two-step equations', position: 2, templates: [] },
    {
      id: 3,
      code: 'distributive',
      name: 'Distributive property',
      position: 3,
      templates: [
        {
          id: 7, workspace_id: 3, pattern: '{a}(x + {b}) = {c}',
          params: [ { name: 'a', min: 2, max: 9, nonzero: true }, { name: 'b', min: -9, max: 9, nonzero: true }, { name: 'c', min: -200, max: 200, nonzero: false } ],
          derived: 'c', solution: { min: -10, max: 10 }, skills: [{ id: 4, code: 'distribute', name: 'Distribute' }], problem_count: 143, updated_at: '2026-12-01T08:00:00Z',
        },
      ],
    },
  ],
};

test.beforeEach(async ({ page, context }) => {
  await withSession(context);
  await asTeacher(page);
});

test('editor previews instances (debounced) and shows the pattern error from the server', async ({ page }) => {
  const bodies: { pattern: string }[] = [];
  await page.route('**/api/templates/preview', async (r) => {
    const body = r.request().postDataJSON();
    bodies.push(body);
    if (body.pattern.includes('{d}')) {
      await r.fulfill(json({ ok: false, error: { field: 'pattern', message: 'Pattern error at character 9: {d} has no range.', position: 9 }, instances: [], skills: [] }));
    } else await r.fallback();
  });
  await page.goto('/templates');
  const preview = page.getByRole('region', { name: 'Preview' });
  await expect(preview).toContainText('3(x − 2) = 12');
  await expect(preview).toContainText('Divide by the coefficient');
  const n = bodies.length;
  await page.getByLabel('Pattern').press('End');
  await page.getByLabel('Pattern').pressSequentially(' + {d}', { delay: 30 });
  await expect(page.getByText('Pattern error at character 9: {d} has no range.')).toBeVisible();
  expect(bodies.length - n).toBeLessThanOrEqual(2); // 300 ms debounce, not per key
  expect(bodies.at(-1)?.pattern).toBe('{a}(x + {b}) = {c} + {d}');
  await expect(page.getByLabel('Pattern')).toHaveAttribute('aria-invalid', 'true');
  await expectNoSeriousA11y(page, 'templates editor');
});

test('save updates the template, Ctrl+S saves too', async ({ page }) => {
  await page.goto('/templates');
  await expect(page.getByRole('option', { name: /\{a\}\(x \+ \{b\}\) = \{c\}/ })).toHaveAttribute('aria-selected', 'true');
  await page.getByLabel('a min').fill('2');
  const put = page.waitForRequest((r) => r.url().endsWith('/api/templates/7') && r.method() === 'PUT');
  await page.getByRole('button', { name: 'Save template' }).click();
  const body = (await put).postDataJSON();
  expect(body.params[0]).toEqual({ name: 'a', min: 2, max: 9, nonzero: true });
  expect(body.workspace_id).toBe(3);
  await expect(page.getByTestId('toast').filter({ hasText: 'Template saved.' })).toBeVisible();
  const put2 = page.waitForRequest((r) => r.url().endsWith('/api/templates/7') && r.method() === 'PUT');
  await page.getByLabel('Pattern').press('Control+s');
  await put2;
});

test('tabs per workspace move with arrows; empty workspace offers New template, which POSTs', async ({ page }) => {
  await page.route('**/api/templates', (r) => (r.request().method() === 'GET' ? r.fulfill(json(LIST)) : r.fallback()));
  await page.goto('/templates');
  const dist = page.getByRole('tab', { name: /Distributive property/ });
  await expect(dist).toHaveAttribute('aria-selected', 'true');
  await dist.focus();
  await page.keyboard.press('ArrowLeft');
  const two = page.getByRole('tab', { name: /Two-step equations/ });
  await expect(two).toBeFocused();
  await expect(two).toHaveAttribute('aria-selected', 'true');
  await expect(page.getByRole('heading', { name: 'No templates in this workspace' })).toBeVisible();
  await page.getByRole('tabpanel').getByRole('button', { name: 'New template' }).click();
  await expect(page.getByRole('heading', { name: 'New template' })).toBeVisible();
  await expect(page.getByLabel('Pattern')).toBeFocused();
  const post = page.waitForRequest((r) => r.url().endsWith('/api/templates') && r.method() === 'POST');
  await page.getByRole('button', { name: 'Save template' }).click();
  expect((await post).postDataJSON()).toMatchObject({ workspace_id: 2, pattern: '{a}x + {b} = {c}', derived: 'c' });
});

test('delete asks first: dialog traps focus, Esc cancels, confirm deletes', async ({ page }) => {
  await page.goto('/templates');
  const del = page.getByRole('button', { name: 'Delete template' });
  await del.click();
  const dlg = page.getByRole('dialog', { name: 'Delete template?' });
  await expect(dlg).toHaveAttribute('aria-modal', 'true');
  await expectNoSeriousA11y(page, 'confirm dialog');
  await page.keyboard.press('Tab');
  await page.keyboard.press('Tab');
  await page.keyboard.press('Tab');
  await expect(dlg.getByRole('button', { name: 'Cancel' })).toBeFocused();
  await page.keyboard.press('Escape');
  await expect(dlg).toBeHidden();
  await expect(del).toBeFocused();
  await del.click();
  const req = page.waitForRequest((r) => r.url().endsWith('/api/templates/7') && r.method() === 'DELETE');
  await dlg.getByRole('button', { name: 'Delete template' }).click();
  await req;
  await expect(page.getByTestId('toast').filter({ hasText: 'Template deleted.' })).toBeVisible();
});
