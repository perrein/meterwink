import preact from '@preact/preset-vite';
import { defineConfig } from 'vite';
import { languages } from './languages.js';

// `npm run dev` shows changes at once, with the data of the simulator, or of a board:
// METER=http://192.168.1.20 npm run dev
const target = process.env.METER ?? 'http://localhost:8080';

export default defineConfig({
  plugins: [languages, preact()],
  server: { proxy: { '/api': { target, changeOrigin: true } } },
  build: {
    target: 'es2022',
    // The fonts stay in files, which browsers keep.
    assetsInlineLimit: 0,
    modulePreload: { polyfill: false },
  },
});
