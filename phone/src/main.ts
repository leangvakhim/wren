import { mount } from 'svelte';
import '../../src/app.css';
import './phone.css';
import App from './App.svelte';
import { watchSystemTheme } from './theme';

// Light / dark: the phone's own setting unless chosen in Settings → Appearance.
watchSystemTheme();

mount(App, { target: document.getElementById('app')! });
