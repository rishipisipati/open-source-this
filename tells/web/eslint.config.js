import js from '@eslint/js';
import svelte from 'eslint-plugin-svelte';
import globals from 'globals';
import ts from 'typescript-eslint';

// Privacy rules (ADR §10): app code may not store, send or log anything.
const STORAGE_GLOBALS = [
  'localStorage', 'sessionStorage', 'indexedDB', 'caches', 'fetch', 'XMLHttpRequest', 'WebSocket', 'EventSource',
  'BroadcastChannel', 'SharedWorker', 'cookieStore',
].map((name) => ({ name, message: 'Tells stores and sends nothing: this API is banned in app code.' }));
const banned = (object, property) => ({ object, property, message: 'Banned in Tells app code (privacy).' });
const STORAGE_PROPS = [
  ...['window', 'self', 'globalThis'].flatMap((o) =>
    ['localStorage', 'sessionStorage', 'indexedDB', 'caches', 'fetch', 'cookieStore'].map((p) => banned(o, p)),
  ),
  banned('navigator', 'storage'),
  banned('navigator', 'serviceWorker'),
  banned('navigator', 'sendBeacon'),
  banned('document', 'cookie'),
  banned('history', 'pushState'),
  banned('console', 'log'), banned('console', 'info'), banned('console', 'warn'),
  banned('console', 'error'), banned('console', 'debug'), banned('console', 'table'),
];
const SYNTAX = [
  {
    selector: "CallExpression[callee.property.name='replaceState'][arguments.0.type!='Literal']",
    message: 'history.replaceState only with a null state: history must never carry data.',
  },
  {
    selector: "CallExpression[callee.property.name='setAttribute'][arguments.0.value='style']",
    message: "Inline styles are blocked by style-src 'self'. Use Svelte style: directives or classes.",
  },
  { selector: "SvelteAttribute[key.name='style']", message: "No style attributes (CSP style-src 'self'). Use style: directives." },
  { selector: "MemberExpression[property.name='getDirectory']", message: 'OPFS is banned (privacy).' },
  { selector: "NewExpression[callee.name='Function']", message: 'No new Function (CSP).' },
  { selector: "CallExpression[callee.property.name='arrayBuffer']", message: 'The main thread never reads file bytes.' },
];

export default ts.config(
  { ignores: ['dist/', 'node_modules/', 'src/wasm/pkg/', 'test-results/', 'playwright-report/'] },
  js.configs.recommended,
  ...ts.configs.recommended,
  ...svelte.configs.recommended,
  {
    languageOptions: { globals: { ...globals.browser } },
  },
  {
    files: ['**/*.svelte', '**/*.svelte.ts'],
    languageOptions: { parserOptions: { parser: ts.parser, extraFileExtensions: ['.svelte'] } },
  },
  {
    files: ['src/**/*.ts', 'src/**/*.svelte'],
    rules: {
      'no-restricted-globals': ['error', ...STORAGE_GLOBALS, { name: 'console', message: 'No console output in app code.' }],
      'no-restricted-properties': ['error', ...STORAGE_PROPS],
      'no-restricted-syntax': ['error', ...SYNTAX],
    },
  },
  {
    files: ['src/worker/**/*.ts'],
    languageOptions: { globals: { ...globals.worker } },
  },
  {
    files: ['tests/**/*.ts', 'scripts/**/*.mjs', 'vite-plugins/**/*.ts', '*.config.ts', '*.config.js'],
    languageOptions: { globals: { ...globals.node } },
  },
  {
    rules: {
      'svelte/no-at-html-tags': 'error',
      // Plain Sets/Maps here are deliberately non-reactive scratch values.
      'svelte/prefer-svelte-reactivity': 'off',
      '@typescript-eslint/no-unused-vars': ['error', { argsIgnorePattern: '^_', varsIgnorePattern: '^_' }],
    },
  },
);
