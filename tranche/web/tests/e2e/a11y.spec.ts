import { test } from '@playwright/test';
import { C, PRIYA, SCENARIO, signIn, ready, expectNoSeriousA11y } from './helpers';

const screens: { name: string; path: string; h1: string | RegExp; prep?: (p: import('@playwright/test').Page) => Promise<void> }[] = [
  { name: 'overview', path: C, h1: 'Northwind Robotics' },
  { name: 'cap table', path: `${C}/captable`, h1: 'Cap table' },
  { name: 'ledger', path: `${C}/ledger`, h1: 'Ledger' },
  { name: 'ledger drawer', path: `${C}/ledger/new?type=grant_options`, h1: 'Ledger' },
  { name: 'stakeholders', path: `${C}/stakeholders`, h1: 'Stakeholders' },
  { name: 'stakeholder detail', path: `${C}/stakeholders/${PRIYA}`, h1: 'Priya Nair' },
  { name: 'share classes', path: `${C}/classes`, h1: 'Share classes' },
  { name: 'rounds', path: `${C}/rounds`, h1: 'Round scenarios' },
  {
    name: 'round editor + explain',
    path: `${C}/rounds/${SCENARIO}`,
    h1: /^Round scenario: /,
    prep: async (p) => {
      await p.getByRole('button', { name: /price per share\. Press Enter to explain/ }).first().click();
      await p.getByRole('complementary', { name: /Explain/ }).waitFor();
    },
  },
  { name: 'compare', path: `${C}/rounds/compare?ids=${SCENARIO},${SCENARIO.replace(/1$/, '2')}`, h1: 'Compare scenarios' },
  { name: 'exit', path: `${C}/exit?value=45000000`, h1: 'Exit waterfall' },
  { name: 'import', path: `${C}/ledger/import`, h1: 'Import CSV' },
  { name: 'settings', path: `${C}/settings`, h1: 'Settings' },
  { name: 'companies', path: '/companies', h1: 'Companies' },
  { name: 'palette', path: C, h1: 'Northwind Robotics', prep: async (p) => p.keyboard.press('Control+k') },
];

for (const theme of ['light', 'dark'] as const) {
  test.describe(`axe (${theme})`, () => {
    test.beforeEach(async ({ context, baseURL, page }) => {
      await signIn(context, baseURL);
      await page.emulateMedia({ colorScheme: theme, reducedMotion: 'reduce' });
    });
    for (const s of screens) {
      test(`${s.name} has no serious or critical violations`, async ({ page }) => {
        await page.goto(s.path);
        await ready(page, s.h1);
        await page.waitForLoadState('networkidle');
        if (s.prep) await s.prep(page);
        await page.waitForTimeout(300);
        await expectNoSeriousA11y(page);
      });
    }
  });
}

test('sign-in page has no serious or critical violations', async ({ page }) => {
  await page.goto('/login');
  await ready(page, 'Sign in to Tranche');
  await expectNoSeriousA11y(page);
});
