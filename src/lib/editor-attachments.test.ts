// @vitest-environment jsdom
import { describe, expect, it, vi } from 'vitest';

vi.mock('@tauri-apps/api/webview', () => ({ getCurrentWebview: () => ({}) }));

import { history, undo } from '@codemirror/commands';
import { EditorState } from '@codemirror/state';
import { EditorView } from '@codemirror/view';
import { insertIntoView, storeAndInsert, type PendingAttachment, type StoreAndInsertDeps } from './editor-attachments';

const UUID = 'f7e435db-9740-4a2a-8e57-b439c4f8bb18';

/** A text buffer stand-in and the calls `storeAndInsert` made. */
function harness(value = 'hello world', pageKey = 'vault/page') {
  const doc = { value, start: value.length, end: value.length };
  let key: string | null = pageKey;
  const errors: string[] = [];
  const inserted: { start: number; end: number; text: string }[] = [];
  let insertedCalls = 0;
  const deps: StoreAndInsertDeps = {
    getText: () => doc.value,
    getSelection: () => ({ start: doc.start, end: doc.end }),
    getPageKey: () => key,
    isDisposed: () => false,
    insert: (start, end, text) => {
      inserted.push({ start, end, text });
      doc.value = doc.value.slice(0, start) + text + doc.value.slice(end);
    },
    onInserted: () => insertedCalls++,
    onError: (message) => errors.push(message),
  };
  return {
    textarea: doc,
    deps,
    errors,
    inserted,
    insertedCalls: () => insertedCalls,
    switchPage: () => (key = 'vault/other'),
  };
}

const ok = (name: string, uuid = UUID): PendingAttachment => ({ name, store: async () => ({ uuid, name }) });
const failing = (name: string): PendingAttachment => ({
  name,
  store: () => Promise.reject(new Error('Permission denied')),
});

describe('storeAndInsert', () => {
  it('inserts references at the drop point', async () => {
    const h = harness();
    await storeAndInsert([ok('photo.png'), ok('report.pdf')], { start: 6, end: 6, value: 'hello world' }, h.deps);
    expect(h.textarea.value).toBe(`hello ![photo.png](cerbo:///${UUID})\n[report.pdf](cerbo:///${UUID})world`);
    expect(h.insertedCalls()).toBe(1);
    expect(h.errors).toEqual([]);
  });

  it('reports a failed copy by name and inserts nothing', async () => {
    const h = harness();
    await storeAndInsert([failing('report.pdf')], { start: 6, end: 6, value: 'hello world' }, h.deps);
    expect(h.textarea.value).toBe('hello world');
    expect(h.inserted).toEqual([]);
    expect(h.insertedCalls()).toBe(0);
    expect(h.errors).toEqual(['Could not attach report.pdf: Permission denied']);
  });

  it('links the files that were stored and names the one that failed', async () => {
    const h = harness();
    await storeAndInsert([failing('a.pdf'), ok('b.png')], null, h.deps);
    expect(h.textarea.value).toBe(`hello world![b.png](cerbo:///${UUID})`);
    expect(h.errors).toEqual(['Could not attach a.pdf: Permission denied']);
  });

  it('does not insert into another page opened while storing', async () => {
    const h = harness();
    const item: PendingAttachment = {
      name: 'photo.png',
      store: async () => {
        h.switchPage();
        return { uuid: UUID, name: 'photo.png' };
      },
    };
    await storeAndInsert([item], { start: 0, end: 0, value: 'hello world' }, h.deps);
    expect(h.textarea.value).toBe('hello world');
    expect(h.insertedCalls()).toBe(0);
    expect(h.errors[0]).toMatch(/page changed/);
  });

  it('moves the drop point past text typed while storing', async () => {
    const h = harness();
    const item: PendingAttachment = {
      name: 'photo.png',
      store: async () => {
        h.textarea.value = '137 hello world';
        return { uuid: UUID, name: 'photo.png' };
      },
    };
    await storeAndInsert([item], { start: 6, end: 6, value: 'hello world' }, h.deps);
    expect(h.textarea.value).toBe(`137 hello ![photo.png](cerbo:///${UUID})world`);
  });

  it('falls back to the caret when the drop point was edited away', async () => {
    const h = harness();
    const item: PendingAttachment = {
      name: 'photo.png',
      store: async () => {
        h.textarea.value = 'hello';
        h.textarea.start = h.textarea.end = 5;
        return { uuid: UUID, name: 'photo.png' };
      },
    };
    await storeAndInsert([item], { start: 6, end: 11, value: 'hello world' }, h.deps);
    expect(h.textarea.value).toBe(`hello![photo.png](cerbo:///${UUID})`);
  });
});

describe('insertIntoView', () => {
  function open(doc: string) {
    return new EditorView({ state: EditorState.create({ doc, extensions: [history()] }), parent: document.body });
  }

  it('inserts the reference at the point and puts the caret after it', () => {
    const view = open('hello world');
    insertIntoView(view, 6, 6, `[a.pdf](cerbo:///${UUID})`, 'input.drop');
    expect(view.state.doc.toString()).toBe(`hello [a.pdf](cerbo:///${UUID})world`);
    expect(view.state.selection.main.head).toBe(6 + `[a.pdf](cerbo:///${UUID})`.length);
    view.destroy();
  });

  it('is one undo step, also for several references', () => {
    const view = open('hello world');
    insertIntoView(view, 5, 5, `\n[a](cerbo:///${UUID})\n![b](cerbo:///${UUID})`, 'input.paste');
    expect(undo(view)).toBe(true);
    expect(view.state.doc.toString()).toBe('hello world');
    view.destroy();
  });

  it('clamps a point past the end of the page', () => {
    const view = open('abc');
    insertIntoView(view, 99, 120, 'X', 'input.drop');
    expect(view.state.doc.toString()).toBe('abcX');
    view.destroy();
  });
});
