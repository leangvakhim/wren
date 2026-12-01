import { defineConfig } from 'vite';
import { fileURLToPath } from 'node:url';

const here = fileURLToPath(new URL('.', import.meta.url));

// One self-contained script (React, React DOM, Lucide, Recharts, Sucrase and
// Wren's renderer) that Wren's local server sends to React designs.
export default defineConfig({
  root: here,
  logLevel: 'warn',
  define: { 'process.env.NODE_ENV': '"production"' },
  build: {
    outDir: fileURLToPath(new URL('../src-tauri/design-runtime', import.meta.url)),
    emptyOutDir: false,
    target: 'es2020',
    minify: true,
    rollupOptions: {
      // lucide-react marks files "use client" (React Server Components); meaningless here.
      onwarn(w, warn) {
        if (w.code !== 'MODULE_LEVEL_DIRECTIVE') warn(w);
      },
    },
    lib: { entry: 'runtime.ts', name: 'WrenDesign', formats: ['iife'], fileName: () => 'runtime.js' },
  },
});
