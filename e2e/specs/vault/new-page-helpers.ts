// Shared steps for specs that make pages. Ctrl+N makes an "Untitled" page at
// once, opens it in Write mode and selects the title in its H1, so typing
// names it (spec `page-crud`).
import { $, browser } from '@wdio/globals';

/** The tree rows' labels, with a folder path prefix: `notes/rust/Ownership`. */
function treeHas(title: string, path: string): Promise<boolean> {
  return browser.execute(
    (t, p) =>
      Array.from(document.querySelectorAll('.page-list .item.page')).some(
        (li) => li.querySelector('.label')?.textContent === t && (li.getAttribute('data-path') ?? '') === p,
      ),
    title,
    path,
  );
}

/**
 * Make page `title` the way a user does: Ctrl+N, type the title over the
 * selected "Untitled". With `path`, the page is then moved into that folder
 * through the Move dialog. Leaves the page open (in preview when moved).
 */
export async function createPage(title: string, path = ''): Promise<void> {
  // Ctrl+N must not land in a closing dialog or menu.
  await browser.keys(['Control', 'n']);
  try {
    await browser.waitUntil(
      () =>
        browser.execute(() => {
          const ta = document.activeElement as HTMLTextAreaElement | null;
          return (
            !!ta &&
            ta.matches('.carta-input textarea') &&
            ta.value.slice(ta.selectionStart, ta.selectionEnd) === 'Untitled'
          );
        }),
      { timeout: 10_000 },
    );
  } catch {
    const seen = await browser.execute(() => {
      const a = document.activeElement as HTMLElement | null;
      const ta = document.querySelector('.carta-input textarea') as HTMLTextAreaElement | null;
      return {
        active: a ? `${a.tagName}.${a.className}` : null,
        value: ta?.value.slice(0, 40),
        sel: ta ? [ta.selectionStart, ta.selectionEnd] : null,
        dialogs: Array.from(document.querySelectorAll('[role="dialog"]')).map((d) => d.textContent?.slice(0, 60)),
        restored: document.querySelector('[data-caret-restored]')?.getAttribute('data-caret-restored'),
      };
    });
    throw new Error(`the new page did not open with its title selected: ${JSON.stringify(seen)}`);
  }
  // Type over the selection. browser.keys drops repeated characters in
  // WebKitWebDriver ("Toolbar" lands as "Tolbar"), so insert the text the way
  // typing does: it replaces the selection and fires an input event.
  await browser.execute((t) => document.execCommand('insertText', false, t), title);
  // The autosave writes the H1 and the title follows it into the tree.
  try {
    await browser.waitUntil(() => treeHas(title, ''), { timeout: 10_000 });
  } catch {
    const disk = await browser.execute(async () => {
      const t = (window as unknown as { __TAURI_INTERNALS__: { invoke: (c: string, a?: unknown) => Promise<unknown> } }).__TAURI_INTERNALS__;
      const pages = (await t.invoke('page_list')) as { uuid: string; title: string }[];
      return Promise.all(pages.map(async (p) => `${p.title}=${JSON.stringify(((await t.invoke('page_read', { uuid: p.uuid })) as string).slice(0, 30))}`));
    });
    const seen = await browser.execute(() => ({
      dot: !!document.querySelector('[data-testid="toolbar-save-dot"]'),
      restored: document.querySelector('[data-caret-restored]')?.getAttribute('data-caret-restored'),
      rows: Array.from(document.querySelectorAll('.page-list .item.page')).map(
        (li) => `${li.getAttribute('data-path') ?? ''}|${li.querySelector('.label')?.textContent}`,
      ),
      editor: (document.querySelector('.carta-input textarea') as HTMLTextAreaElement | null)?.value.slice(0, 80),
    }));
    throw new Error(`"${title}" did not appear in the tree: ${JSON.stringify(seen)} disk=${JSON.stringify(disk)}`);
  }
  if (!path) return;

  // Esc leaves the editor; M opens the Move dialog with the path selected.
  await browser.keys('Escape');
  await browser.keys('m');
  const input = $('#move-path');
  await input.waitForDisplayed({ timeout: 10_000 });
  // The dialog selects the current path: type the new one over it.
  await browser.execute((t) => document.execCommand('insertText', false, t), path);
  await browser.keys('Enter');
  await input.waitForDisplayed({ reverse: true, timeout: 10_000 });
  await browser.waitUntil(() => treeHas(title, path), {
    timeout: 10_000,
    timeoutMsg: `"${title}" did not move to ${path}`,
  });
}
