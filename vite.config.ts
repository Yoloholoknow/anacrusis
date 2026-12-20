import { svelte } from '@sveltejs/vite-plugin-svelte';
import { defineConfig } from 'vite';

// Port 1420 is what tauri.conf.json's devUrl expects.
export default defineConfig({
  plugins: [svelte()],
  // A build made for the app (Tauri and scripts/bundle.mjs set this variable)
  // leaves the sample-data backend out altogether.
  define: { __ANACRUSIS_REAL__: JSON.stringify(!!process.env.TAURI_ENV_PLATFORM) },
  clearScreen: false,
  server: { port: 1420, strictPort: true },
  build: { target: 'safari16' },
});
