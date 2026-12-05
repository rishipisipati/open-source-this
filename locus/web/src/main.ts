import '@fontsource-variable/hanken-grotesk';
import '@fontsource-variable/spline-sans-mono';
import 'katex/dist/katex.min.css';
import './app.css';
import { mount } from 'svelte';
import App from './App.svelte';

const app = mount(App, { target: document.getElementById('app') as HTMLElement });
export default app;
