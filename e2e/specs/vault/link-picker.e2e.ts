import { $, browser, expect } from '@wdio/globals';
import { asDesktop, asPhone, expectOnScreen } from '../phone.ts';
import { blurActive, caret, caretToEnd, editorFocused, editorInput, editorText, focusEditor, setEditorText } from '../editor-helpers.ts';

// Specs `cerbo-link-autocomplete` and `live-preview-editing` (pickers): the
// link (`[`), emoji (`:`) and mention (`]{`) pickers in the CodeMirror write
// mode, on the desktop and the phone layout. Typing
// goes through real key events so the picker sees the same `input` and
// `keydown` events as with a user. The fixture vault holds one object, the
// "Index" page, which is also the page being edited.
//
// WebKitWebDriver reports no rendered text, so the assertions read the DOM.

const INDEX_UUID = 'ba079793-b2ff-4ca6-ba88-8764ce6668c3';
const INDEX_LINK = `[Index](cerbo:///${INDEX_UUID})`;

const textarea = () => editorInput();
const activeIsEditor = () =>
  browser.execute(() => document.activeElement?.classList.contains('cm-content') ?? false);
const picker = () => $('.wikilink-autocomplete');

/** Textarea value and caret offset. */
async function editorState(): Promise<{ value: string; caret: number }> {
  return { value: await editorText(), caret: (await caret()).from };
}

/** Replace the page text with `text` through the editor and put the caret at the end. */
async function resetText(text: string) {
  await setEditorText(text);
  await caretToEnd();
}

async function type(text: string) {
  await browser.keys(text.split(''));
}

async function expectClosed() {
  // Give a wrongly opened picker a frame to appear before asserting.
  await browser.pause(150);
  await expect(picker()).not.toExist();
}

for (const [size, resize] of [
  ['desktop', asDesktop],
  ['phone', asPhone],
] as const) {
  describe(`link picker on [ (${size})`, () => {
  before(async () => {
    // The page list is a drawer on the phone: open the page on the desktop layout first.
    await asDesktop();
    const page = $('.page-list .page-btn');
    await page.waitForExist({ timeout: 30_000 });
    await browser.execute(() => document.querySelector<HTMLElement>('.page-list .page-btn')!.click());
    // `i` enters write mode when no input has focus.
    if (!(await $('.page-editor.write-mode').isExisting())) {
      await blurActive();
      await browser.keys('i');
    }
    await textarea().waitForExist({ timeout: 10_000 });
    await resize();
    // Let the layout switch settle before the first key.
    await browser.pause(500);
    await focusEditor();
    await browser.waitUntil(() => editorFocused(), { timeout: 10_000, timeoutMsg: 'editor never got focus' });
  });
  after(asDesktop);

  it('opens with a search field mirroring the query and inserts on Enter', async () => {
    await resetText('See ');
    await type('[Ind');
    await picker().waitForExist({ timeout: 5_000 });
    await expectOnScreen('.wikilink-autocomplete');
    await expect($('.link-picker-query')).toHaveElementProperty('value', 'Ind');
    const titles = await browser.execute(() =>
      Array.from(document.querySelectorAll('.wikilink-autocomplete-item .object-title'), (e) => e.textContent),
    );
    expect(titles).toEqual(['Index']);
    // Focus stays in the editor while the picker is open.
    expect(await activeIsEditor()).toBe(true);

    await browser.keys('Enter');
    await expect(picker()).not.toExist();
    const { value, caret } = await editorState();
    expect(value).toBe(`See ${INDEX_LINK}`);
    expect(caret).toBe(value.length);
  });

  it('inserts on Tab', async () => {
    await resetText('');
    await type('[in');
    await picker().waitForExist({ timeout: 5_000 });
    await browser.keys('Tab');
    const { value, caret } = await editorState();
    expect(value).toBe(INDEX_LINK);
    expect(caret).toBe(value.length);
  });

  it('inserts on click and keeps focus in the editor', async () => {
    await resetText('A ');
    await type('[');
    const item = $('.wikilink-autocomplete-item');
    await item.waitForExist({ timeout: 5_000 });
    // A synthetic press: WebDriver pointer coordinates land off-target in this
    // frameless window (see tree-editing.e2e.ts).
    await browser.execute(() => {
      document
        .querySelector('.wikilink-autocomplete-item')!
        .dispatchEvent(new MouseEvent('mousedown', { bubbles: true, cancelable: true, button: 0 }));
    });
    const { value, caret } = await editorState();
    expect(value).toBe(`A ${INDEX_LINK}`);
    expect(caret).toBe(value.length);
    expect(await activeIsEditor()).toBe(true);
  });

  it('moves the selection with ArrowDown/ArrowUp and inserts it on Enter', async () => {
    // With the single fixture object both keys wrap around onto it; the
    // multi-row moves are covered by `moveSelection` unit tests.
    await resetText('B ');
    await type('[');
    await picker().waitForExist({ timeout: 5_000 });
    await browser.keys('ArrowDown');
    await browser.keys('ArrowUp');
    await expect(picker()).toExist();
    await expect($('.wikilink-autocomplete-item.selected .object-title')).toHaveElementProperty('textContent', 'Index');
    // The arrows did not move the editor caret.
    expect((await editorState()).caret).toBe(3);
    await browser.keys('Enter');
    const { value, caret } = await editorState();
    expect(value).toBe(`B ${INDEX_LINK}`);
    expect(caret).toBe(value.length);
  });

  it('shows the empty state for no matches', async () => {
    await resetText('');
    await type('[zzz');
    await picker().waitForExist({ timeout: 5_000 });
    await expect($('.link-picker-empty')).toHaveElementProperty('textContent', 'No objects found');
  });

  it('dismisses with Escape, keeps the text and stays in write mode', async () => {
    await resetText('');
    await type('[In');
    await picker().waitForExist({ timeout: 5_000 });
    await browser.keys('Escape');
    await expect(picker()).not.toExist();
    await type('d');
    await expectClosed();
    expect((await editorState()).value).toBe('[Ind');
    await expect(textarea()).toBeDisplayed();
  });

  it('dismisses with ] and with a space right after [', async () => {
    await resetText('');
    await type('[In');
    await picker().waitForExist({ timeout: 5_000 });
    await type(']');
    await expectClosed();
    expect((await editorState()).value).toBe('[In]');

    await resetText('x ');
    await type('[');
    await picker().waitForExist({ timeout: 5_000 });
    await type(' ');
    await expectClosed();
    expect((await editorState()).value).toBe('x [ ');
  });

  it('does not open for a task-list checkbox or in code', async () => {
    await resetText('- ');
    await type('[');
    await expectClosed();

    await resetText('`code ');
    await type('[');
    await expectClosed();

    await resetText('```\n');
    await type('[');
    await expectClosed();
  });

  it('keeps the [[ trigger', async () => {
    await resetText('');
    await type('[[Ind');
    await picker().waitForExist({ timeout: 5_000 });
    await browser.keys('Enter');
    expect((await editorState()).value).toBe(INDEX_LINK);
  });

  it('inserts as one undo step', async () => {
    await resetText('Undo ');
    await type('[In');
    await picker().waitForExist({ timeout: 5_000 });
    await browser.keys('Enter');
    expect((await editorState()).value).toBe(`Undo ${INDEX_LINK}`);
    await browser.keys(['Control', 'z']);
    await browser.waitUntil(async () => (await editorText()) === 'Undo [In', {
      timeout: 5_000,
      timeoutMsg: 'one Ctrl+Z did not take the whole link back to the typed text',
    });
  });

  it('opens next to the caret and stays on screen', async () => {
    await resetText('Next to the caret ');
    await type('[');
    await picker().waitForExist({ timeout: 5_000 });
    await expectOnScreen('.wikilink-autocomplete');
    const near = await browser.execute(() => {
      const view = (window as unknown as { __cerboEditor: { coordsAtPos(pos: number): { left: number; bottom: number } | null; state: { doc: { length: number } } } }).__cerboEditor;
      const caretRect = view.coordsAtPos(view.state.doc.length - 1)!;
      const box = document.querySelector('.wikilink-autocomplete')!.getBoundingClientRect();
      return { dx: Math.abs(box.left - caretRect.left), dy: Math.abs(box.top - caretRect.bottom) };
    });
    // Below the caret, unless pushed left by the window's edge.
    expect(near.dy).toBeLessThan(40);
  });

  it('offers emoji for :name, inserts the shortcode and undoes it in one step', async () => {
    await resetText('Hi ');
    await type(':smi');
    await $('[data-testid="page-emoji-picker"]').waitForDisplayed({ timeout: 10_000 });
    await expectOnScreen('[data-testid="page-emoji-picker"]');
    const names = await browser.execute(() =>
      Array.from(document.querySelectorAll('[data-testid="page-emoji-picker"] .object-title'), (e) => e.textContent),
    );
    expect(names).toContain(':smile:');
    expect(await activeIsEditor()).toBe(true);
    await browser.keys('ArrowDown');
    await browser.keys('Enter');
    await expect($('[data-testid="page-emoji-picker"]')).not.toExist();
    const { value, caret } = await editorState();
    expect(value).toMatch(/^Hi :[a-z_0-9+-]+:$/);
    expect(caret).toBe(value.length);
    await browser.keys(['Control', 'z']);
    await browser.waitUntil(async () => (await editorText()) === 'Hi :smi', { timeout: 5_000 });
  });

  it('does not offer emoji for a time, a URL or code', async () => {
    for (const text of ['at 10', 'see https', '`', '```\n']) {
      await resetText(text);
      await type(text.startsWith('at') ? ':30' : text.startsWith('see') ? '://x' : ':smi');
      await browser.pause(150);
      await expect($('[data-testid="page-emoji-picker"]')).not.toExist();
    }
  });

  it('keeps Escape for the emoji picker, then leaves for the preview', async () => {
    await resetText('');
    await type(':smi');
    await $('[data-testid="page-emoji-picker"]').waitForDisplayed({ timeout: 10_000 });
    await browser.keys('Escape');
    await expect($('[data-testid="page-emoji-picker"]')).not.toExist();
    await expect(textarea()).toBeDisplayed();
    expect((await editorState()).value).toBe(':smi');
  });

  it('offers the prefixes of the vault for a mention and completes the prefix', async () => {
    await resetText('[Berlin]');
    await type('{');
    const mention = $('[data-testid="page-mention-picker"]');
    await mention.waitForDisplayed({ timeout: 10_000 });
    await expectOnScreen('[data-testid="page-mention-picker"]');
    await type('sch');
    await browser.waitUntil(
      () =>
        browser.execute(() =>
          Array.from(document.querySelectorAll('[data-testid="page-mention-picker"] .object-title'), (e) => e.textContent).includes('schema:'),
        ),
      { timeout: 5_000, timeoutMsg: 'the schema prefix was not offered' },
    );
    await browser.keys('Enter');
    await expect(mention).not.toExist();
    const { value, caret } = await editorState();
    expect(value).toBe('[Berlin]{schema:');
    expect(caret).toBe(value.length);
  });
  });
}
