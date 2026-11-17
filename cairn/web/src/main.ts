import '@fontsource-variable/nunito';
import '@fontsource-variable/inter';
import '@fontsource-variable/jetbrains-mono';
import './app.css';
import { mount } from 'svelte';
import App from './App.svelte';
import { startRouter } from './lib/router.svelte';

startRouter();
const target = document.getElementById('app');
if (!target) throw new Error('#app missing');
export default mount(App, { target });
