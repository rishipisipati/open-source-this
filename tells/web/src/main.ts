import './app.css';
import { mount } from 'svelte';
import App from './App.svelte';
import { APP_NAME } from './lib/brand';

document.title = APP_NAME;
// Load every bundled font now, during page load, so no font request happens later
// (for example when a Greek name first appears after an import).
document.fonts.forEach((f) => {
  void f.load().catch(() => undefined);
});
const target = document.getElementById('app');
if (target) mount(App, { target });
