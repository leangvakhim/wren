import { defineConfig } from 'vite';
import { svelte } from '@sveltejs/vite-plugin-svelte';
import { fileURLToPath } from 'node:url';
import { copyFileSync, mkdirSync } from 'node:fs';

// The phone page: built into relay/public, which the relay serves.
// `base: './'` so it also works when the relay lives under a path.
const here = fileURLToPath(new URL('.', import.meta.url));

export default defineConfig({
  root: here,
  base: './',
  plugins: [
    svelte({ configFile: false }),
    {
      // Wren's design runtime (React, Tailwind, ...), for designs in the sealed preview.
      name: 'wren-design-runtime',
      closeBundle() {
        const from = fileURLToPath(new URL('../src-tauri/design-runtime/', import.meta.url));
        const to = fileURLToPath(new URL('../relay/public/design/', import.meta.url));
        mkdirSync(to, { recursive: true });
        for (const f of ['runtime.js', 'tailwind.js', 'LICENSES.txt']) copyFileSync(from + f, to + f);
      },
    },
  ],
  build: {
    outDir: fileURLToPath(new URL('../relay/public', import.meta.url)),
    emptyOutDir: true,
    target: 'es2022',
    // No inline scripts or data: modules (the relay's CSP forbids them).
    assetsInlineLimit: 0,
  },
  server: { port: 1430, strictPort: true },
});
