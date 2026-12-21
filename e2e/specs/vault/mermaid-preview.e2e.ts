import { $, browser } from '@wdio/globals';
import { createPage } from './new-page-helpers.ts';
import { editorInput, setEditorText } from '../editor-helpers.ts';
import { asDesktop, asPhone, expectOnScreen } from '../phone.ts';

// A ```mermaid block in a page is drawn as a diagram in the preview; other
// markdown (tables) still renders as before.

const TITLE = 'Mermaid Diagram';
const BODY = [
  '| n | name |',
  '|---|------|',
  '| 137 | fine |',
  '',
  '```mermaid',
  'flowchart LR',
  '  Idea --> Draft --> Done',
  '```',
  '',
  '```mermaid',
  'this is not a diagram',
  '```',
  '',
].join('\n');

describe('mermaid in the preview', () => {
  before(async () => {
    await $('.page-list .page-btn').waitForDisplayed({ timeout: 30_000 });
    await createPage(TITLE);
  });

  it('draws the diagram and reports a broken one', async () => {
    const textarea = editorInput();
    await textarea.waitForExist({ timeout: 10_000 });
    // setValue drops the newlines in WebKitWebDriver: set the text as an input event would.
    await setEditorText(BODY);
    await browser.keys('Escape');

    await browser.waitUntil(
      () =>
        browser.execute(
          () => document.querySelector('[data-testid="page-preview"] .mermaid-diagram svg')?.textContent?.includes('Draft') ?? false,
        ),
      { timeout: 20_000, timeoutMsg: 'the mermaid block was not drawn with its labels' },
    );
    await $('[data-testid="page-preview"] .mermaid-diagram[data-mermaid-error]').waitForExist({
      timeout: 10_000,
      timeoutMsg: 'the broken block shows no error',
    });
    const state = await browser.execute(() => {
      const r = document.querySelector('[data-testid="page-preview"]')!;
      return {
        cell: r.querySelector('table td')?.textContent,
        labels: r.querySelector('.mermaid-diagram svg')?.textContent ?? '',
        pre: r.querySelectorAll('pre.shiki .language-mermaid').length,
      };
    });
    if (state.cell !== '137') throw new Error(`table not rendered: ${JSON.stringify(state)}`);
    if (state.pre !== 0) throw new Error(`a mermaid block was highlighted as code: ${JSON.stringify(state)}`);
  });

  // Spec `visual-zoom`: a click on a drawn diagram opens the fullscreen viewer.
  const viewer = () => $('[data-testid="zoom-viewer"]');
  const scale = async () => Number(await viewer().getAttribute('data-scale'));
  const percent = async () => (await $('[data-testid="zoom-percent"]').getProperty('textContent'))?.toString().trim();

  async function openDiagram() {
    await $('[data-testid="page-preview"] .mermaid-diagram:not([data-mermaid-error])').click();
    await viewer().waitForExist({ timeout: 5_000, timeoutMsg: 'a click on the diagram did not open the viewer' });
    await browser.waitUntil(
      () => browser.execute(() => !!document.querySelector('[data-testid="zoom-content"] svg')?.textContent?.includes('Draft')),
      { timeout: 5_000, timeoutMsg: 'the viewer does not show the diagram' },
    );
  }

  it('opens the diagram fullscreen and zooms it', async () => {
    await openDiagram();
    const fitted = await scale();

    await $('[data-testid="zoom-in"]').click();
    await browser.waitUntil(async () => Math.abs((await scale()) / fitted - 1.25) < 0.01, {
      timeout: 5_000,
      timeoutMsg: 'Zoom in did not grow the diagram by 25%',
    });
    expect(await percent()).toBe(`${Math.round(fitted * 125)}%`);

    // The wheel zooms toward the pointer; WebDriver has no wheel here, so send the event.
    const before = await scale();
    await browser.execute(() => {
      const stage = document.querySelector('[data-testid="zoom-stage"]')!;
      stage.dispatchEvent(new WheelEvent('wheel', { deltaY: -137, clientX: 300, clientY: 300, bubbles: true, cancelable: true }));
    });
    await browser.waitUntil(async () => (await scale()) > before, { timeout: 5_000, timeoutMsg: 'the wheel did not zoom in' });

    // Sharp at any zoom: the SVG box is resized, not scaled as a bitmap.
    const sized = await browser.execute(() => {
      const c = document.querySelector<HTMLElement>('[data-testid="zoom-content"]')!;
      return { transform: c.style.transform, width: c.getBoundingClientRect().width, svg: c.querySelector('svg')!.getBoundingClientRect().width };
    });
    expect(sized.transform).not.toContain('scale');
    expect(Math.abs(sized.width - sized.svg)).toBeLessThan(1);

    await $('[data-testid="zoom-actual"]').click();
    await browser.waitUntil(async () => (await percent()) === '100%', { timeout: 5_000, timeoutMsg: '100% did not show the own size' });
    await $('[data-testid="zoom-fit"]').click();
    await browser.waitUntil(async () => Math.abs((await scale()) - fitted) < 0.001, { timeout: 5_000, timeoutMsg: 'Fit did not fit again' });
  });

  it('closes on Esc and keeps the page in preview', async () => {
    await browser.keys('Escape');
    await viewer().waitForExist({ reverse: true, timeout: 5_000, timeoutMsg: 'Esc did not close the viewer' });
    await expect($('[data-testid="page-preview"] .mermaid-diagram svg')).toExist();
  });

  it('shows its buttons on a phone and closes', async () => {
    await asPhone();
    try {
      await openDiagram();
      for (const id of ['zoom-out', 'zoom-percent', 'zoom-in', 'zoom-fit', 'zoom-actual', 'zoom-close']) {
        await expectOnScreen(`[data-testid="${id}"]`);
      }
      await $('[data-testid="zoom-close"]').click();
      await viewer().waitForExist({ reverse: true, timeout: 5_000, timeoutMsg: 'Close did not close the viewer' });
    } finally {
      await asDesktop();
    }
  });
});
