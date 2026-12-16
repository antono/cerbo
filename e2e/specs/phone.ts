import { $, browser, expect } from '@wdio/globals';

/**
 * Phone-sized runs (AGENTS.md, "Mobile e2e"): every view and feature is also
 * tested at this size. The window is resized, so the app takes its narrow
 * layout; WebDriver cannot fake a touch screen, so `pointer: coarse` styles
 * are not covered here.
 */
export const PHONE = { width: 390, height: 640 } as const;
export const DESKTOP = { width: 1200, height: 760 } as const;

async function resize(width: number, height: number, widthClass: 'wide' | 'narrow') {
  await browser.setWindowSize(width, height);
  await browser.waitUntil(
    async () => (await $('[data-testid="window-toolbar"]').getAttribute('data-width-class')) === widthClass,
    { timeout: 10_000, timeoutMsg: `layout did not switch to ${widthClass} at ${width}px` },
  );
}

/** Make the window phone-sized and wait for the narrow layout. */
export const asPhone = () => resize(PHONE.width, PHONE.height, 'narrow');

/** Back to the session's desktop size. */
export const asDesktop = () => resize(DESKTOP.width, DESKTOP.height, 'wide');

/** The box of the first element matching `selector`, and the viewport's size. */
async function box(selector: string) {
  return browser.execute((s) => {
    const r = document.querySelector(s)?.getBoundingClientRect();
    return {
      found: !!r,
      top: r?.top ?? 0,
      left: r?.left ?? 0,
      bottom: r?.bottom ?? 0,
      right: r?.right ?? 0,
      vw: document.documentElement.clientWidth,
      vh: document.documentElement.clientHeight,
    };
  }, selector);
}

/** `selector` lies wholly on screen: nothing of it past an edge of the window. */
export async function expectOnScreen(selector: string) {
  const b = await box(selector);
  expect({ selector, found: b.found }).toEqual({ selector, found: true });
  expect({ selector, top: b.top >= 0, left: b.left >= 0, bottom: b.bottom <= b.vh + 0.5, right: b.right <= b.vw + 0.5 }).toEqual({
    selector,
    top: true,
    left: true,
    bottom: true,
    right: true,
  });
}

/**
 * `selector` scrolls when its content is taller than it: scrolled to the end,
 * it moved. Content that fits needs no scrolling and passes.
 */
export async function expectScrollsToEnd(selector: string) {
  const r = await browser.execute((s) => {
    const el = document.querySelector(s) as HTMLElement | null;
    if (!el) return null;
    const overflows = el.scrollHeight > el.clientHeight + 1;
    el.scrollTop = el.scrollHeight;
    return { overflows, scrolled: el.scrollTop > 0 };
  }, selector);
  expect(r).not.toBeNull();
  if (r!.overflows) expect(r!.scrolled).toBe(true);
}

/**
 * `selector` can be brought on screen by scrolling: every scrollable
 * ancestor (overflow auto or scroll) is scrolled to show it, then it must lie
 * wholly on screen. An ancestor that clips without scrolling leaves it out of
 * reach and fails.
 */
export async function expectReachable(selector: string) {
  await browser.execute((s) => {
    const el = document.querySelector(s) as HTMLElement | null;
    for (let p = el?.parentElement; p; p = p.parentElement) {
      const oy = getComputedStyle(p).overflowY;
      if ((oy === 'auto' || oy === 'scroll') && p.scrollHeight > p.clientHeight) {
        const r = el!.getBoundingClientRect();
        const pr = p.getBoundingClientRect();
        if (r.bottom > pr.bottom) p.scrollTop += r.bottom - pr.bottom + 8;
        else if (r.top < pr.top) p.scrollTop -= pr.top - r.top + 8;
      }
    }
  }, selector);
  await expectOnScreen(selector);
}

/**
 * Make the dialog `selector` twice as tall as the screen, as on a phone whose
 * visible area is smaller than the page thinks (system bars, the largest
 * system text). Returns a function that undoes it.
 */
export async function enlarge(selector: string): Promise<() => Promise<void>> {
  await browser.execute((s) => {
    const style = document.createElement('style');
    style.id = 'e2e-enlarge';
    style.textContent = `${s} { max-height: none !important; min-height: 200vh !important; }`;
    document.head.appendChild(style);
  }, selector);
  return async () => {
    await browser.execute(() => document.getElementById('e2e-enlarge')?.remove());
  };
}

/**
 * Wait until `selector` is on screen and done moving: a drawer or sheet that
 * slides in is "displayed" from its first frame, and a click aimed at it
 * before the slide ends lands beside the button.
 */
export async function waitForSettled(selector: string) {
  await $(selector).waitForDisplayed({ timeout: 5_000 });
  await browser.waitUntil(
    () =>
      browser.execute(
        (s) => (document.querySelector(s)?.getAnimations({ subtree: true }) ?? []).every((a) => a.playState !== 'running'),
        selector,
      ),
    { timeout: 5_000, timeoutMsg: `${selector} still moving` },
  );
}
