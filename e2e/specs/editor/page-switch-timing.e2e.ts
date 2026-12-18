import { $, browser, expect } from '@wdio/globals';
import { LARGE_PAGE_UUID } from '../../fixtures/large-page.ts';
import { EDITOR_INPUT, EDITOR_TEXT_SOURCE } from '../editor-helpers.ts';

// Spec `page-open-performance`: how long opening and leaving the 137 KB
// fixture page takes, in preview and in Write mode.
//
// For each switch the page records, in one script: the click, the time until
// the new text is shown (open only) and every gap between two animation
// frames in the following window (3 s after an open, 1 s after a leave). The
// numbers are printed. They are asserted against the budgets only with
// CERBO_SWITCH_BUDGET=1: the budgets hold on the reference machine, not on a
// virtual X display.
//
// The selectors are the only part that depends on the editor implementation.

const INDEX_UUID = 'ba079793-b2ff-4ca6-ba88-8764ce6668c3';

const ASSERT_BUDGET = process.env.CERBO_SWITCH_BUDGET === '1';

const TEXT_VISIBLE_MS = 300;
const OPEN_FRAME_GAP_MS = 200;
const OPEN_WINDOW_MS = 3_000;
const LEAVE_FRAME_GAP_MS = 100;
const LEAVE_WINDOW_MS = 1_000;

type Mode = 'preview' | 'write';

const SELECTORS = {
  // What shows the page's text: the first heading of the preview, the value of the editor.
  previewHeading: '[data-testid="page-preview"] h1',
  editorInput: EDITOR_INPUT,
};

interface Timing {
  /** Click → the new text shown; NaN when it never showed in the window. */
  visibleMs: number;
  /** Longest gap between two animation frames in the window, from the click. */
  maxGapMs: number;
  frames: number;
}

async function waitForRow(uuid: string) {
  await $(`.page-list .item.page[data-uuid="${uuid}"] .page-btn`).waitForDisplayed({ timeout: 30_000 });
}

/** Opens a page and waits until it is the active one and has settled. */
async function openPage(uuid: string) {
  await waitForRow(uuid);
  const row = $(`.page-list .item.page[data-uuid="${uuid}"] .page-btn`);
  await browser.waitUntil(
    async () => {
      const active = await browser.execute(
        (id: string) => !!document.querySelector(`.page-list .item.page.active[data-uuid="${id}"]`),
        uuid,
      );
      if (!active) await row.click().catch(() => {});
      return active;
    },
    { timeout: 30_000, interval: 1_000, timeoutMsg: `page ${uuid} did not open` },
  );
  // Let highlighting, tables and the outline finish before the next measurement.
  await browser.pause(4_000);
}

async function setMode(mode: Mode) {
  const isWrite = await $('.page-editor.write-mode').isExisting();
  if ((mode === 'write') !== isWrite) await $('[data-testid="floating-mode"]').click();
  if (mode === 'write') await $(SELECTORS.editorInput).waitForExist({ timeout: 10_000 });
  else await $(SELECTORS.previewHeading).waitForExist({ timeout: 10_000 });
  await browser.pause(1_000);
}

/** Text the mode shows for the open page. */
const SHOWN_TEXT = `(function (mode, sel) {
  if (mode === 'write') {
    var input = document.querySelector(sel.editorInput);
    return input ? (${EDITOR_TEXT_SOURCE})(input) : '';
  }
  var h = document.querySelector(sel.previewHeading);
  return h ? h.textContent || '' : '';
})`;

/**
 * Clicks the row of `uuid` from inside the page and records the open time and
 * the frame gaps of the next `windowMs`.
 */
async function switchTo(uuid: string, mode: Mode, windowMs: number): Promise<Timing> {
  const before = await browser.execute(`return ${SHOWN_TEXT}(arguments[0], arguments[1])`, mode, SELECTORS);
  await waitForRow(uuid);
  // The script runs in the page and stores its result on `window`: the
  // driver has no async execute, so the result is polled below.
  await browser.execute(
    (id: string, m: string, sel: unknown, shown: string, previous: string, windowMs: number) => {
      const w = window as unknown as { __switch?: Timing };
      w.__switch = undefined;
      const read = new Function('return ' + shown)() as (m: string, s: unknown) => string;
      const row = document.querySelector<HTMLElement>(`.page-list .item.page[data-uuid="${id}"] .page-btn`)!;
      const t0 = performance.now();
      row.click();
      let last = t0;
      let maxGap = 0;
      let frames = 0;
      let visible = NaN;
      const frame = (now: number) => {
        frames++;
        maxGap = Math.max(maxGap, now - last);
        last = now;
        if (Number.isNaN(visible)) {
          const text = read(m, sel);
          if (text && text !== previous) visible = performance.now() - t0;
        }
        if (now - t0 < windowMs) requestAnimationFrame(frame);
        else w.__switch = { visibleMs: visible, maxGapMs: maxGap, frames };
      };
      requestAnimationFrame(frame);
    },
    uuid,
    mode,
    SELECTORS,
    SHOWN_TEXT,
    before,
    windowMs,
  );
  await browser.waitUntil(
    async () => !!(await browser.execute(() => (window as unknown as { __switch?: Timing }).__switch)),
    { timeout: windowMs + 10_000, interval: 250, timeoutMsg: 'the frame recorder did not finish' },
  );
  return (await browser.execute(() => (window as unknown as { __switch: Timing }).__switch)) as Timing;
}

function report(label: string, t: Timing) {
  console.log(
    `[page-switch-timing] ${label}: text visible ${Number.isNaN(t.visibleMs) ? 'never' : t.visibleMs.toFixed(0) + ' ms'}, ` +
      `longest frame gap ${t.maxGapMs.toFixed(0)} ms, ${t.frames} frames`,
  );
}

describe('page switch timing', () => {
  for (const mode of ['preview', 'write'] as const) {
    it(`opens the 137 KB page from a small one in ${mode}`, async () => {
      await openPage(INDEX_UUID);
      await setMode(mode);
      const t = await switchTo(LARGE_PAGE_UUID, mode, OPEN_WINDOW_MS);
      report(`small → 137 KB, ${mode}`, t);
      expect(t.frames).toBeGreaterThan(0);
      expect(Number.isNaN(t.visibleMs)).toBe(false);
      if (ASSERT_BUDGET) {
        expect(t.visibleMs).toBeLessThanOrEqual(TEXT_VISIBLE_MS);
        expect(t.maxGapMs).toBeLessThanOrEqual(OPEN_FRAME_GAP_MS);
      }
    });

    it(`leaves the 137 KB page for a small one in ${mode}`, async () => {
      await openPage(LARGE_PAGE_UUID);
      await setMode(mode);
      const t = await switchTo(INDEX_UUID, mode, LEAVE_WINDOW_MS);
      report(`137 KB → small, ${mode}`, t);
      expect(t.frames).toBeGreaterThan(0);
      if (ASSERT_BUDGET) expect(t.maxGapMs).toBeLessThanOrEqual(LEAVE_FRAME_GAP_MS);
    });
  }
});
