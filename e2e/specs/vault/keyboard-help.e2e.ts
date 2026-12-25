import { $, browser, expect } from '@wdio/globals';

// Keyboard shortcuts help (`help.shortcuts`, F1): its groups, rows built from
// the action registry (so the hotkeys shown are the ones that work), and the
// ways to close it: Escape, F1 again, the close button, the backdrop, and
// opening it from command mode.
//
// WebKitWebDriver reports no rendered text, so the assertions read the DOM.

const helpModal = () => $('.modal-content[role="dialog"] .shortcuts-layout');

/** `{ description: "Ctrl+Shift+E" }` for every row of the help, keys joined by their separator. */
function rows(): Promise<Record<string, string>> {
  return browser.execute(() => {
    const out: Record<string, string> = {};
    for (const row of document.querySelectorAll('.shortcuts-layout .shortcut-row')) {
      const desc = row.querySelector('.desc')?.textContent?.trim() ?? '';
      const keys = Array.from(row.querySelectorAll('.keys > *'), (el) =>
        el.tagName === 'KBD' ? (el.textContent ?? '').trim() : (el.textContent ?? '').trim() === '+' ? '+' : ` ${(el.textContent ?? '').trim()} `,
      ).join('');
      out[desc] = keys;
    }
    return out;
  });
}

function groups(): Promise<string[]> {
  return browser.execute(() =>
    Array.from(document.querySelectorAll('.shortcuts-layout .shortcut-group'), (s) => s.getAttribute('aria-label') ?? ''),
  );
}

async function openWithF1() {
  await browser.execute(() => (document.activeElement as HTMLElement | null)?.blur());
  await browser.keys('F1');
  await helpModal().waitForDisplayed({ timeout: 10_000 });
}

async function expectClosed() {
  await helpModal().waitForExist({ reverse: true, timeout: 10_000 });
}

describe('keyboard shortcuts help', () => {
  before(async () => {
    await $('.page-list .page-btn').waitForDisplayed({ timeout: 30_000 });
  });

  it('opens with F1 and lists the five groups', async () => {
    await openWithF1();
    expect(await browser.execute(() => document.querySelector('.modal-content .modal-header h2')?.textContent)).toBe(
      'Keyboard Shortcuts',
    );
    expect(await groups()).toEqual(['App actions', 'Navigation', 'Sidebar tree', 'Preview mode', 'Write mode']);
  });

  it('shows the registry hotkeys of app actions and navigation', async () => {
    const r = await rows();
    expect(r['Open vault selector']).toBe('Ctrl+O');
    expect(r['Close active dialog or modal']).toBe('Esc');
    expect(r['Go back in history']).toBe('Alt+←');
    expect(r['Go forward in history']).toBe('Alt+→');
    expect(r['Next page (Vim-style)']).toBe('J');
    expect(r['Previous page (Vim-style)']).toBe('K');
    expect(r['Switch between edit and preview']).toBe('Ctrl+E');
    expect(r['Next row']).toBe('j or ↓');
    // The keys of the editor and the tree, which are not registry actions.
    expect(r['Bold']).toBe('Ctrl+B');
    expect(r['Italic']).toBe('Ctrl+I');
    expect(r['Back to preview']).toBe('Esc');
    expect(r['Start writing (also Ctrl I, or a double click)']).toBe('i');
    expect(r['Delete object (in a view: remove the row)']).toBe('Del or Backspace');
    // Every row has at least one key and a description.
    for (const [desc, keys] of Object.entries(r)) {
      expect(desc.length).toBeGreaterThan(0);
      expect(keys.length).toBeGreaterThan(0);
    }
  });

  it('closes with Escape', async () => {
    await browser.keys('Escape');
    await expectClosed();
  });

  it('toggles with F1', async () => {
    await openWithF1();
    await browser.keys('F1');
    await expectClosed();
  });

  it('closes with its close button', async () => {
    await openWithF1();
    await $('.modal-content .modal-header .close-btn').click();
    await expectClosed();
  });

  it('closes on a backdrop click but not on a click inside', async () => {
    await openWithF1();
    await browser.execute(() => (document.querySelector('.shortcuts-layout') as HTMLElement).click());
    await browser.pause(200);
    await expect(helpModal()).toBeDisplayed();
    await browser.execute(() => {
      const backdrop = document.querySelector('.shortcuts-layout')!.closest('.modal-backdrop') as HTMLElement;
      backdrop.dispatchEvent(new MouseEvent('click', { bubbles: true }));
    });
    await expectClosed();
  });

  it('opens from command mode', async () => {
    await browser.keys(['Control', 'Shift', 'p']);
    await $('.search-modal .search-input').waitForDisplayed({ timeout: 10_000 });
    await browser.keys('hotkeys'.split(''));
    await browser.waitUntil(
      () =>
        browser.execute(
          () => document.querySelector('.search-modal .command-item.selected')?.getAttribute('data-action') ?? null,
        ),
      { timeout: 10_000, timeoutMsg: 'no command selected' },
    ).then((id) => expect(id).toBe('help.shortcuts'));
    await browser.keys('Enter');
    await $('.search-modal').waitForExist({ reverse: true, timeout: 10_000 });
    await helpModal().waitForDisplayed({ timeout: 10_000 });
    await browser.keys('Escape');
    await expectClosed();
  });
});
