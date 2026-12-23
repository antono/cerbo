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

  it('reveals at the left edge and hides when the pointer leaves', async () => {
    await sidebar().waitForExist({ timeout: 30_000 });
    await hideSidebar();

    await pointerTo(2);
    await sidebar().waitForExist({ timeout: 5_000 });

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
