import { defineConfig } from 'vite';
import { svelte } from '@sveltejs/vite-plugin-svelte';
import tailwindcss from '@tailwindcss/vite';
import { resolve } from 'node:path';

// The design system's showcase: a standalone page, not part of the app's
// build. `bun run catalog` serves it at http://localhost:6100 (in a git
// worktree at its own port, $CERBO_CATALOG_PORT: scripts/dev-ports.sh).
export default defineConfig({
  root: import.meta.dirname,
  plugins: [tailwindcss(), svelte()],
  resolve: {
    alias: { '#lib': resolve(import.meta.dirname, '../src/lib') },
  },
  server: { port: Number(process.env.CERBO_CATALOG_PORT ?? 6100), strictPort: true },
  build: {
    outDir: resolve(import.meta.dirname, '../build-catalog'),
    emptyOutDir: true,
  },
});
