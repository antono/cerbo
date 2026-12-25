import { $, browser, expect } from '@wdio/globals';
import { asDesktop, asPhone } from '../phone.ts';

// Spec `sidebar-navigation`, "The hidden sidebar comes back at the left edge":
// with the sidebar hidden (Ctrl+\), a mouse pointer at the left edge of the
// window reveals it; moving away hides it again unless the person shows it.
describe('the hidden sidebar comes back at the left edge', () => {
  const sidebar = () => $('aside.sidebar');

  /** Move the mouse pointer to a viewport point (no click, just the position). */
  async function pointerTo(x: number, y = 400) {
    await browser.action('pointer').move({ origin: 'viewport', x, y }).perform();
  }

  /** Ctrl+\ hides the docked sidebar (spec `keyboard-shortcuts`). */
  async function hideSidebar() {
    if (await sidebar().isExisting()) await browser.keys(['Control', '\\']);
    await sidebar().waitForExist({ reverse: true, timeout: 10_000 });
  }

  /** The peeked panel's slide-in (design D4) has settled: no transform left. */
  async function waitForSlideSettled() {
    await browser.waitUntil(
      async () =>
        (await browser.execute(
          () => getComputedStyle(document.querySelector('aside.sidebar')!).transform,
        )) === 'none',
      { timeout: 3_000, timeoutMsg: 'the peeked sidebar did not settle after its slide' },
    );
  }

  it('reveals at the left edge and hides when the pointer leaves', async () => {
    await sidebar().waitForExist({ timeout: 30_000 });
    await hideSidebar();

    // The page with the sidebar hidden, before it peeks: its box must not move.
    const mainBefore = await browser.execute(() => {
      const r = document.querySelector('main.main-area')!.getBoundingClientRect();
      return { left: r.left, width: r.width };
    });

    await pointerTo(2);
    await sidebar().waitForExist({ timeout: 5_000 });
    await waitForSlideSettled();

    // It is a real, full-width tree floating over the page, not a 2px sliver.
    const peek = await browser.execute(() => {
      const el = document.querySelector('aside.sidebar')!;
      const r = el.getBoundingClientRect();
      const toolbar = document.querySelector('header.window-toolbar')!.getBoundingClientRect();
      return {
        width: r.width,
        left: r.left,
        top: r.top,
        bottom: r.bottom,
        position: getComputedStyle(el).position,
        rows: el.querySelectorAll('[role="treeitem"]').length,
        toolbarBottom: toolbar.bottom,
        innerHeight: window.innerHeight,
      };
    });
    expect(peek.width).toBeGreaterThanOrEqual(200);
    expect(peek.left).toBe(0);
    expect(peek.position).toBe('absolute');
    expect(peek.rows).toBeGreaterThan(0);

    // The content area's full height (design D5): below the window toolbar,
    // down to the window's bottom edge — no gap that would show the page
    // under the panel, and the toolbar stays uncovered.
    expect(peek.top).toBeCloseTo(peek.toolbarBottom, 0);
    expect(peek.bottom).toBeCloseTo(peek.innerHeight, 0);

    // The page did not reflow: same left edge and same width.
    const mainAfter = await browser.execute(() => {
      const r = document.querySelector('main.main-area')!.getBoundingClientRect();
      return { left: r.left, width: r.width };
    });
    expect(mainAfter).toEqual(mainBefore);

    // Away from both the edge and the revealed sidebar: it hides again.
    await pointerTo(600);
    await sidebar().waitForExist({ reverse: true, timeout: 5_000 });
  });

  it('keeps a sidebar the person shows', async () => {
    await browser.keys(['Control', '\\']);
    await sidebar().waitForExist({ timeout: 5_000 });

    await pointerTo(600);
    expect(await sidebar().isExisting()).toBe(true);
  });

  it('does not dock the sidebar at the edge on a phone', async () => {
    await asPhone();
    await pointerTo(2);
    expect(await sidebar().isExisting()).toBe(false);
    await asDesktop();
  });
});
