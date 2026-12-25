import { $, browser, expect } from '@wdio/globals';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { sessionRoot } from '../../session.ts';

// Spec `application-lifecycle` "Window size is saved on every close" (change
// `remember-window-size-on-close`): closing the window the way the window
// manager does (not the in-app quit flow) saves the size, and a fresh app on
// the same config dir opens at it.

const uiToml = () => join(sessionRoot(), 'config', 'cerbo', 'ui.toml');

/** The `[windowBounds]` of `ui.toml`, or null when none is written yet. */
function savedBounds(): { width: number; height: number } | null {
  const text = readFileSync(uiToml(), 'utf8');
  const match = /\[windowBounds\]\s*\nwidth = ([0-9.]+)\nheight = ([0-9.]+)/.exec(text);
  return match ? { width: Number(match[1]), height: Number(match[2]) } : null;
}

/** Wait without WebDriver calls: the window (and its session) is going away. */
async function waitFor(test: () => boolean, what: string, timeout = 20_000) {
  const deadline = Date.now() + timeout;
  while (Date.now() < deadline) {
    if (test()) return;
    await new Promise((resolve) => setTimeout(resolve, 100));
  }
  throw new Error(`timed out waiting for ${what}`);
}

const closeWindow = () => (browser as unknown as { closeWindow: () => Promise<void> }).closeWindow();

describe('window size at close', () => {
  it('saves the size on a window-manager close and restores it on the next start', async () => {
    await $('.page-list .page-btn').waitForDisplayed({ timeout: 30_000 });
    expect(savedBounds()).toEqual({ width: 1200, height: 760 });

    await browser.setWindowSize(900, 650);
    await browser.waitUntil(
      async () => {
        const size = await browser.getWindowSize();
        return Math.abs(size.width - 900) <= 2 && Math.abs(size.height - 650) <= 2;
      },
      { timeout: 10_000, timeoutMsg: 'the window did not resize to 900x650' },
    );

    // Close through the window manager, not the in-app quit flow.
    await closeWindow();
    await waitFor(
      () => {
        const bounds = savedBounds();
        return bounds !== null && Math.abs(bounds.width - 900) <= 2 && Math.abs(bounds.height - 650) <= 2;
      },
      'ui.toml to hold the window size at close',
    );

    // Same launcher, same config dir: a fresh app opens at the saved size.
    await browser.reloadSession();
    await $('.page-list .page-btn').waitForDisplayed({ timeout: 30_000 });
    const restored = await browser.getWindowSize();
    expect(Math.abs(restored.width - 900)).toBeLessThanOrEqual(2);
    expect(Math.abs(restored.height - 650)).toBeLessThanOrEqual(2);
  });
});
