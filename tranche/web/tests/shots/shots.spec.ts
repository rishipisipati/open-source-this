/** Dev screenshots (light + dark) of every main screen with the Northwind fixture. */
import { test, type Page } from '@playwright/test';
import { installFixtureApi } from '../fixtures/mockApi';
import { CID, scenarios, fixtureIds } from '../fixtures/northwind';

const OUT = 'screenshots-dev';
const c = `/c/${CID}`;

const screens: { name: string; path: string; prep?: (p: Page) => Promise<void> }[] = [
  { name: 'login', path: '/login' },
  { name: 'companies', path: '/companies' },
  { name: 'overview', path: c },
  { name: 'captable', path: `${c}/captable` },
  { name: 'captable-asof', path: `${c}/captable?asOf=2024-06-30&view=class` },
  { name: 'ledger', path: `${c}/ledger` },
  { name: 'ledger-drawer', path: `${c}/ledger/new?type=grant_options` },
  { name: 'stakeholders', path: `${c}/stakeholders` },
  { name: 'stakeholder', path: `${c}/stakeholders/${fixtureIds.sid(3)}` },
  { name: 'classes', path: `${c}/classes` },
  { name: 'rounds', path: `${c}/rounds` },
  {
    name: 'round-editor',
    path: `${c}/rounds/${scenarios[0]?.id}`,
    prep: async (p) => {
      await p.getByRole('button', { name: /price per share\. Press Enter to explain/i }).first().click();
    },
  },
  { name: 'compare', path: `${c}/rounds/compare?ids=${scenarios.map((s) => s.id).join(',')}` },
  { name: 'exit', path: `${c}/exit?value=45000000` },
  { name: 'import', path: `${c}/ledger/import` },
  { name: 'settings', path: `${c}/settings` },
  {
    name: 'palette',
    path: c,
    prep: async (p) => {
      await p.keyboard.press('Control+k');
      await p.keyboard.type('pri');
    },
  },
];

for (const theme of ['light', 'dark'] as const) {
  for (const s of screens) {
    test(`${s.name} ${theme}`, async ({ page }) => {
      await installFixtureApi(page);
      await page.addInitScript((t) => localStorage.setItem('tranche.theme', t), theme);
      await page.emulateMedia({ colorScheme: theme, reducedMotion: 'reduce' });
      await page.goto(s.path);
      await page.waitForLoadState('networkidle');
      await page.waitForTimeout(400);
      if (s.prep) {
        await s.prep(page);
        await page.waitForTimeout(500);
      }
      await page.screenshot({ path: `${OUT}/${s.name}-${theme}.png` });
    });
  }
}
