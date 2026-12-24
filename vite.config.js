// Tauri doesn't have a Node.js server to do proper SSR
// so we use adapter-static with a fallback to index.html to put the site in SPA mode
// See: https://svelte.dev/docs/kit/single-page-apps
// See: https://v2.tauri.app/start/frontend/sveltekit/ for more info
import adapter from "@sveltejs/adapter-static";
import { vitePreprocess } from "@sveltejs/vite-plugin-svelte";
import tailwindcss from "@tailwindcss/vite";
import { defineConfig } from "vite";
import { configDefaults } from "vitest/config";
import { sveltekit } from "@sveltejs/kit/vite";

const host = process.env.TAURI_DEV_HOST;
// This checkout's own ports in the dev shell (scripts/dev-ports.sh).
const devPort = Number(process.env.CERBO_DEV_PORT ?? 1420);
const hmrPort = Number(process.env.CERBO_DEV_HMR_PORT ?? 1421);

// A mobile build: the Tauri CLI sets TAURI_ENV_PLATFORM for the frontend build
// it runs (`tauri android build` gives "android"). CERBO_MOBILE=1 forces the
// mobile UI in a desktop build, to try it without a phone. Read through
// `IS_MOBILE` in src/lib/platform.ts.
const mobile =
  ["android", "ios"].includes(process.env.TAURI_ENV_PLATFORM ?? "") ||
  process.env.CERBO_MOBILE === "1";

// https://vite.dev/config/
export default defineConfig(async () => ({
  define: {
    __CERBO_MOBILE__: JSON.stringify(mobile),
  },
  plugins: [
    tailwindcss(),
    sveltekit({
      preprocess: vitePreprocess(),
      adapter: adapter({ fallback: "index.html" }),
    }),
  ],

  // Vite options tailored for Tauri development and only applied in `tauri dev` or `tauri build`
  //
  // 1. prevent Vite from obscuring rust errors
  clearScreen: false,
  // 2. tauri expects a fixed port, fail if that port is not available
  server: {
    port: devPort,
    strictPort: true,
    host: host || false,
    hmr: host
      ? {
          protocol: "ws",
          host,
          port: hmrPort,
        }
      : undefined,
    watch: {
      // 3. tell Vite to ignore watching `src-tauri`
      ignored: ["**/src-tauri/**"],
    },
  },

  // Svelte components mounted in vitest (jsdom) need the client build of svelte
  resolve: process.env.VITEST ? { conditions: ["browser"] } : undefined,

  test: {
    // direnv caches flake inputs (including copies of this repo) under .direnv;
    // agent worktrees under .claude/worktrees hold other checkouts of it
    exclude: [...configDefaults.exclude, ".direnv/**", ".claude/**"],
    // Core's object type table, which the app reads at start-up.
    setupFiles: ["src/test-setup.ts"],
  },
}));
