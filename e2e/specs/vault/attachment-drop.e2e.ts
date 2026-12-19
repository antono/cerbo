import { $, browser, expect } from '@wdio/globals';
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { caretToEnd, editorInput, editorText, editorTopLeft, selectAllInEditor, typeInEditor, withEditor } from '../editor-helpers.ts';
import { asDesktop, asPhone, expectOnScreen } from '../phone.ts';

// Spec `editor-attachment-drop`: a dropped file, a pasted image and a dropped
// text fragment become Attachment objects, their references land in page.md,
// and the page's attachments panel lists them; a failed copy inserts nothing.
//
// WebDriver cannot drive a native drag or the system clipboard. OS file drops
// are replayed as the `tauri://drag-drop` event Tauri emits for them; paste
// and fragment drops are dispatched on the textarea with a DataTransfer
// stand-in. Everything after the event (copy, insertion, autosave) is the
// real app.

const REFERENCE = /(!?)\[([^\]]+)\]\(cerbo:\/\/\/([0-9a-f-]+)\)/g;

/** References in the editor's textarea. */
async function editorReferences(): Promise<{ image: boolean; name: string; uuid: string }[]> {
  const value = await editorText();
  return Array.from(value.matchAll(new RegExp(REFERENCE.source, 'g')), (m) => ({ image: m[1] === '!', name: m[2], uuid: m[3] }));
}

function invoke<T>(cmd: string, args: Record<string, unknown>): Promise<T> {
  return browser.execute(
    (c, a) => (window as unknown as { __TAURI_INTERNALS__: { invoke: (c: string, a: unknown) => Promise<unknown> } }).__TAURI_INTERNALS__.invoke(c, a),
    cmd,
    args,
  ) as Promise<T>;
}

function currentUuid(): Promise<string | null> {
  return browser.execute(() => document.querySelector('.page-list .item.page.active')?.getAttribute('data-uuid') ?? null);
}

/** Wait until page.md on disk holds `reference` and the page's attachments list `uuid`. */
async function expectSavedAndListed(page: string, reference: string, uuid: string) {
  await browser.waitUntil(async () => (await invoke<string>('page_read', { uuid: page })).includes(reference), {
    timeout: 10_000,
    timeoutMsg: `page.md never contained ${reference}`,
  });
  const listed = await invoke<{ uuid: string; title: string }[]>('attachment_list', { uuid: page });
  expect(listed.map((a) => a.uuid)).toContain(uuid);
  // The panel shows the file's name, not its UUID.
  const name = listed.find((a) => a.uuid === uuid)!.title;
  await browser.waitUntil(
    async () =>
      (await browser.execute(
        (u) => document.querySelector(`.attachments-panel .attachment-item[data-uuid="${u}"] .filename`)?.textContent ?? null,
        uuid,
      )) === name,
    { timeout: 10_000, timeoutMsg: 'the attachments panel does not list the new object by name' },
  );
}

/** Replay an OS file drop of `paths` at the textarea's top-left text. */
async function dropPaths(paths: string[]) {
  const box = await editorTopLeft();
  // On Linux the drop position is in CSS pixels, as GTK reports it.
  const position = { x: box.left + 4, y: box.top + 4 };
  await browser.execute(async (p, position) => {
    const internals = (window as unknown as { __TAURI_INTERNALS__: { invoke: (c: string, a: unknown) => Promise<unknown> } })
      .__TAURI_INTERNALS__;
    await internals.invoke('plugin:event|emit', { event: 'tauri://drag-drop', payload: { paths: p, position } });
  }, paths, position);
}

describe('drop and paste into the editor', () => {
  let page: string;
  let fixtures: string;

  before(async () => {
    fixtures = mkdtempSync(join(tmpdir(), 'cerbo-drop-'));
    writeFileSync(join(fixtures, 'report.pdf'), '%PDF-1.4\n% 137\n%%EOF\n');

    const row = $('.page-list .page-btn');
    await row.waitForDisplayed({ timeout: 30_000 });
    await row.click();
    await browser.waitUntil(async () => !!(await currentUuid()), { timeout: 10_000 });
    page = (await currentUuid())!;
    // The attachments panel lives in the right panel; the toolbar toggle shows it.
    const showPanels = $('[data-testid="toolbar-right-panel"][aria-pressed="false"]');
    if (await showPanels.isExisting()) await showPanels.click();
    // Links is the default tab; the attachments panel is one tab over.
    await $('[data-testid="right-tab-attachments"]').click();
    await $('.attachments-panel').waitForDisplayed({ timeout: 10_000 });
    await browser.execute(() => (document.activeElement as HTMLElement | null)?.blur());
    await browser.keys('i');
    await editorInput().waitForDisplayed({ timeout: 10_000 });
  });

  after(() => {
    if (fixtures) rmSync(fixtures, { recursive: true, force: true });
  });

  it('drops a file from the file manager as an Attachment', async () => {
    const source = join(fixtures, 'report.pdf');
    await dropPaths([source]);

    await browser.waitUntil(async () => (await editorReferences()).some((r) => r.name === 'report.pdf'), {
      timeout: 10_000,
      timeoutMsg: 'no reference was inserted for the dropped file',
    });
    const ref = (await editorReferences()).find((r) => r.name === 'report.pdf')!;
    expect(ref.image).toBe(false);
    await expectSavedAndListed(page, `[report.pdf](cerbo:///${ref.uuid})`, ref.uuid);
  });

  it('reports a failed copy and inserts no reference', async () => {
    await browser.execute(() => {
      // Clear an earlier toast so the one below is this drop's.
      document.querySelector<HTMLButtonElement>('.error-toast .toast-close')?.click();
    });
    const before = await editorText();
    await dropPaths([join(fixtures, 'missing-137.pdf')]);

    const toast = $('.error-toast');
    await toast.waitForDisplayed({ timeout: 10_000 });
    expect(await toast.getText()).toContain('missing-137.pdf');
    expect(await editorText()).toBe(before);
    expect((await editorReferences()).some((r) => r.name === 'missing-137.pdf')).toBe(false);
    await browser.execute(() => document.querySelector<HTMLButtonElement>('.error-toast .toast-close')?.click());
  });

  it('pastes an image as an Attachment at the caret', async () => {
    await caretToEnd();
    await withEditor((textarea) => {
      // A 1×1 PNG.
      const png = Uint8Array.from(
        atob('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg=='),
        (c) => c.charCodeAt(0),
      );
      const file = new File([png], 'fixture.png', { type: 'image/png' });
      const event = new Event('paste', { bubbles: true, cancelable: true });
      Object.defineProperty(event, 'clipboardData', {
        value: { types: ['Files', 'text/html'], files: [file], getData: (t: string) => (t === 'text/html' ? '<img>' : '') },
      });
      textarea.dispatchEvent(event);
    });

    await browser.waitUntil(async () => (await editorReferences()).some((r) => r.name === 'fixture.png'), {
      timeout: 10_000,
      timeoutMsg: 'no reference was inserted for the pasted image',
    });
    const ref = (await editorReferences()).find((r) => r.name === 'fixture.png')!;
    expect(ref.image).toBe(true);
    await expectSavedAndListed(page, `![fixture.png](cerbo:///${ref.uuid})`, ref.uuid);

    // The preview shows the image from the object's file under `vault/`.
    await $('[data-testid="floating-mode"]').click();
    await browser.waitUntil(
      async () =>
        (await browser.execute((u) => {
          const img = document.querySelector<HTMLImageElement>(`img[data-cerbo-uuid="${u}"]`);
          return !!img && img.complete && img.naturalWidth > 0;
        }, ref.uuid)) === true,
      { timeout: 10_000, timeoutMsg: 'the preview did not load the pasted image' },
    );
    await $('[data-testid="floating-mode"]').click();
    await editorInput().waitForDisplayed({ timeout: 10_000 });
  });

  it('drops a text fragment as a .txt Attachment', async () => {
    await withEditor((textarea) => {
      const box = textarea.getBoundingClientRect();
      const event = new Event('drop', { bubbles: true, cancelable: true });
      Object.defineProperties(event, {
        clientX: { value: box.left + 4 },
        clientY: { value: box.top + 4 },
        dataTransfer: {
          value: { types: ['text/plain'], files: [], getData: (t: string) => (t === 'text/plain' ? 'one hundred thirty-seven' : '') },
        },
      });
      textarea.dispatchEvent(event);
    });

    await browser.waitUntil(async () => (await editorReferences()).some((r) => r.name.endsWith('.txt')), {
      timeout: 10_000,
      timeoutMsg: 'no reference was inserted for the dropped text',
    });
    const ref = (await editorReferences()).find((r) => r.name.endsWith('.txt'))!;
    expect(ref.image).toBe(false);
    await expectSavedAndListed(page, `[${ref.name}](cerbo:///${ref.uuid})`, ref.uuid);
  });

  it('deletes an attachment from the panel and keeps the page', async () => {
    const ref = (await editorReferences()).find((r) => r.name === 'report.pdf')!;
    const item = `.attachments-panel .attachment-item[data-uuid="${ref.uuid}"]`;
    await browser.execute((sel) => document.querySelector<HTMLButtonElement>(`${sel} .delete-btn`)!.click(), item);
    const confirm = $('.confirm-modal .btn-danger');
    await confirm.waitForDisplayed({ timeout: 10_000 });
    await confirm.click();
    await $(item).waitForExist({ reverse: true, timeout: 10_000 });

    // The panel once sent the open page's UUID to the delete command.
    expect(await invoke<string>('page_read', { uuid: page })).toContain(`cerbo:///${ref.uuid}`);
    expect(await currentUuid()).toBe(page);
    const listed = await invoke<{ uuid: string }[]>('attachment_list', { uuid: page });
    expect(listed.map((a) => a.uuid)).not.toContain(ref.uuid);
    expect(listed.length).toBeGreaterThan(0);
  });

  it('drops a text fragment at the pointer, not at the caret, as one undo step', async () => {
    await selectAllInEditor();
    await typeInEditor('first line 137\nsecond line 137\nthird line 137');
    await caretToEnd();
    // Client point of the start of "second" in the view, found with coordsAtPos.
    const point = await browser.execute(() => {
      const v = (window as unknown as { __cerboEditor: { state: { doc: { toString(): string } }; coordsAtPos(p: number): { left: number; top: number; bottom: number } } }).__cerboEditor;
      const at = v.state.doc.toString().indexOf('second') + 3;
      const c = v.coordsAtPos(at);
      return { x: c.left + 1, y: (c.top + c.bottom) / 2, at };
    });
    await withEditor((el, x, y) => {
      const event = new Event('drop', { bubbles: true, cancelable: true });
      Object.defineProperties(event, {
        clientX: { value: x },
        clientY: { value: y },
        dataTransfer: { value: { types: ['text/plain'], files: [], getData: (t: string) => (t === 'text/plain' ? 'dropped 137' : '') } },
      });
      el.dispatchEvent(event);
    }, point.x, point.y);

    await browser.waitUntil(async () => (await editorText()).includes('sec['), {
      timeout: 10_000,
      timeoutMsg: 'the reference was not inserted inside the second line',
    });
    const text = await editorText();
    // The reference is inside "second" (offset 3), the third line is intact.
    expect(text).toMatch(/^first line 137\nsec[\s\S]*\.txt\]\(cerbo:\/\/\/[0-9a-f-]+\)ond line 137\nthird line 137$/);

    // One undo removes the whole reference.
    await browser.keys(['Control', 'z']);
    await browser.waitUntil(async () => (await editorText()) === 'first line 137\nsecond line 137\nthird line 137', {
      timeout: 5_000,
      timeoutMsg: 'one undo did not remove the reference',
    });
  });

  it('pastes an image at the caret on a phone-sized window', async () => {
    await asPhone();
    try {
      await selectAllInEditor();
      await typeInEditor('phone 137');
      await caretToEnd();
      await withEditor((el) => {
        const png = Uint8Array.from(
          atob('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg=='),
          (c) => c.charCodeAt(0),
        );
        const file = new File([png], 'phone.png', { type: 'image/png' });
        const event = new Event('paste', { bubbles: true, cancelable: true });
        Object.defineProperty(event, 'clipboardData', {
          value: { types: ['Files', 'text/html'], files: [file], getData: (t: string) => (t === 'text/html' ? '<img>' : '') },
        });
        el.dispatchEvent(event);
      });
      await browser.waitUntil(async () => (await editorReferences()).some((r) => r.name === 'phone.png'), {
        timeout: 10_000,
        timeoutMsg: 'no reference was inserted for the pasted image on a phone',
      });
      expect((await editorText()).startsWith('phone 137')).toBe(true);
      await expectOnScreen('[data-testid="page-editor-input"]');
    } finally {
      await asDesktop();
    }
  });
});
