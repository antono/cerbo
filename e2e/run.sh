#!/usr/bin/env bash
# Runs the desktop e2e suite on a virtual X display, so the app window never
# shows on the desktop or takes the focus. CERBO_E2E_SHOW=1 runs it on the
# real display instead, to watch it.
set -euo pipefail
cd "$(dirname "$0")"
# wdio comes from node_modules, also when run outside `bun run` (e2e-local.sh).
export PATH="$PWD/../node_modules/.bin:$PATH"

if [ "${CERBO_E2E_SHOW:-}" = 1 ] && [ -n "${DISPLAY:-}${WAYLAND_DISPLAY:-}" ]; then
  exec wdio run wdio.conf.ts "$@"
fi

# GTK prefers Wayland when it can reach a compositor: keep the app on Xvfb.
unset WAYLAND_DISPLAY
export GDK_BACKEND=x11
# Xvfb has no GPU: WebKitGTK draws without compositing or DMA-BUF there. Not
# set for `tauri dev` on a real display, where they make the transparent
# window flicker.
export WEBKIT_DISABLE_COMPOSITING_MODE=1 WEBKIT_DISABLE_DMABUF_RENDERER=1
# Xvfb defaults to 100 DPI and a 640x480 screen. WebKitGTK then runs at a
# devicePixelRatio of 100/96, and WebDriver clicks land left of their
# target; the 1200px session window would not fit either.
# -d (Xvfb picks its own display), not -a: -a looks for a free display number
# before Xvfb starts, so two suites started together take the same one.
exec xvfb-run -d -s "-screen 0 1920x1080x24 -dpi 96" wdio run wdio.conf.ts "$@"
