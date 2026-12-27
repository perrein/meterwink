import preact from '@preact/preset-vite';
import { defineConfig } from 'vite';
import { languages } from './languages.js';

// The page that installs the firmware over USB. GitHub Pages serves it, in a folder whose name it does not
// know. `tools/release.py` puts the firmware in `install/public/firmware`.
export default defineConfig({
  root: 'install',
  base: './',
  plugins: [languages, preact()],
  build: { target: 'es2022', assetsInlineLimit: 0, modulePreload: { polyfill: false } },
});
