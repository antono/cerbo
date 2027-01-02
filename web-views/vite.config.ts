import { defineConfig, type Plugin } from 'vite';
import { svelte } from '@sveltejs/vite-plugin-svelte';
import tailwindcss from '@tailwindcss/vite';
import { resolve } from 'node:path';

// The pages `cerbo-gtk` shows in a web view: `bun run build:web-views`. A page
// is made from the same sources as the web desktop. Only what reaches outside
// of it is replaced: Tauri's calls and the app's store, by `host/`.
const here = import.meta.dirname;
const lib = resolve(here, '../src/lib');

const REPLACED: Record<string, string> = {
  '@tauri-apps/api/core': 'host/core.ts',
  '@tauri-apps/plugin-opener': 'host/opener.ts',
  [resolve(lib, 'stores.svelte')]: 'host/stores.svelte.ts',
  [resolve(lib, 'viewers/registry')]: 'host/registry.ts',
  [resolve(lib, 'viewers/ViewerHeader')]: 'host/NoHeader.svelte',
};

function host(): Plugin {
  return {
    name: 'cerbo-host',
    enforce: 'pre',
    resolveId(source, importer) {
      const path =
        source.startsWith('.') && importer
          ? resolve(importer.split('?')[0], '..', source)
          : source.replace(/^#lib/, lib);
      const file = REPLACED[path] ?? REPLACED[path.replace(/\.(js|ts|svelte)$/, '')];
      return file ? resolve(here, file) : null;
    },
  };
}

export default defineConfig({
  root: here,
  base: './',
  plugins: [host(), tailwindcss(), svelte()],
  resolve: { alias: { '#lib': lib } },
  build: {
    outDir: resolve(here, '../build-web-views'),
    emptyOutDir: true,
    modulePreload: false,
    rollupOptions: {
      input: { canvas: resolve(here, 'canvas/index.html') },
      output: { entryFileNames: '[name].js', chunkFileNames: '[name].js', assetFileNames: '[name][extname]' },
    },
  },
});
