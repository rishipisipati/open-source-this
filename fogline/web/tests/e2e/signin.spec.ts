import { test, expect } from '@playwright/test';
import { expectNoSeriousA11y, fulfill } from './helpers';

test.describe('Sign-in', () => {
  test('empty state focuses email, demo hint fills in, sign-in lands on Matches', async ({ page }) => {
    await page.goto('/');
    await expect(page).toHaveURL(/#\/signin$/);
    await expect(page.getByRole('heading', { name: 'Sign in' })).toBeVisible();
    await expect(page.getByLabel('Email')).toBeFocused();
    await expect(page.getByText('Runs on your machine. Nothing leaves it.')).toBeVisible();
    await expect(page.getByText('Demo install:')).toBeVisible();
    await expect(page.getByRole('form', { name: 'Sign in' })).toBeVisible();
    await expect(page.getByLabel('Password')).toHaveAttribute('autocomplete', 'current-password');
    await expectNoSeriousA11y(page);

    await page.getByRole('button', { name: 'Fill in' }).click();
    await expect(page.getByLabel('Email')).toHaveValue('demo@fogline.local');
    await page.getByLabel('Password').press('Enter');
    // Prism answers the login with the example Set-Cookie, so the session cookie is real here.
    await expect(page).toHaveURL(/#\/matches$/);
    await expect(page.getByRole('table', { name: 'Recorded matches' })).toContainText('Shadow Fiend');
  });

  test('loading state disables the form', async ({ page }) => {
    await page.route('**/api/auth/login', async (route) => {
      await new Promise((r) => setTimeout(r, 800));
      await route.continue();
    });
    await page.goto('/#/signin');
    await page.getByLabel('Email').fill('demo@fogline.local');
    await page.getByLabel('Password').fill('fogline-demo');
    await page.getByRole('button', { name: 'Sign in' }).click();
    await expect(page.getByRole('button', { name: 'Signing in…' })).toHaveAttribute('aria-busy', 'true');
    await expect(page.getByLabel('Email')).toBeDisabled();
    await expect(page).toHaveURL(/#\/matches$/);
  });

  test('error states use the spec copy', async ({ page }) => {
    await page.goto('/#/signin');
    await page.getByLabel('Email').fill('demo@fogline.local');
    await page.getByLabel('Password').fill('wrong');

    await fulfill(page, '**/api/auth/login', { type: 'x', title: "That email and password don't match.", status: 401 }, 401);
    await page.getByRole('button', { name: 'Sign in' }).click();
    await expect(page.getByRole('alert')).toHaveText("That email and password don't match.");
    await expectNoSeriousA11y(page);

    await page.unroute('**/api/auth/login');
    await fulfill(page, '**/api/auth/login', { type: 'x', title: 'Too many attempts.', status: 429, retry_after_s: 30 }, 429);
    await page.getByRole('button', { name: 'Sign in' }).click();
    await expect(page.getByRole('alert')).toHaveText('Too many attempts. Try again in 30 seconds.');

    await page.unroute('**/api/auth/login');
    await page.route('**/api/auth/login', (r) => r.abort('connectionrefused'));
    await page.getByRole('button', { name: 'Sign in' }).click();
    await expect(page.getByRole('alert')).toHaveText("Can't reach the Fogline server at 127.0.0.1. Is it running?");
  });
});
