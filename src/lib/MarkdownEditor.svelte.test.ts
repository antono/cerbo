// @vitest-environment jsdom
import { EditorView } from '@codemirror/view';
import { undo } from '@codemirror/commands';
import { StateEffect } from '@codemirror/state';
import { flushSync, mount, unmount } from 'svelte';
import { afterEach, describe, expect, it } from 'vitest';
import MarkdownEditor from './MarkdownEditor.svelte';
import { StateCache, makeState } from './markdown-editor-state.js';

let mounted: ReturnType<typeof mount> | undefined;
afterEach(() => {
  if (mounted) unmount(mounted);
  mounted = undefined;
  document.body.innerHTML = '';
});

function open(props: Record<string, unknown>) {
  let view!: EditorView;
  const state = $state(props);
  mounted = mount(MarkdownEditor, {
    target: document.body,
    props: Object.assign(state, { onready: (v: EditorView) => (view = v) }) as never,
  });
  flushSync();
  return { view, state };
}

describe('MarkdownEditor', () => {
  it('mounts with the page text and the test id', () => {
    const { view } = open({ pageKey: 'a', value: '# Hello' });
    expect(view.state.doc.toString()).toBe('# Hello');
    expect(document.querySelector('.cm-content[data-testid="page-editor-input"]')).toBeTruthy();
  });

  it('marks the scroller and exposes the view to the e2e helpers', () => {
    const { view } = open({ pageKey: 'a', value: 'x' });
    expect(document.querySelector('.cm-scroller[data-testid="page-editor-scroller"]')).toBeTruthy();
    expect((window as unknown as { __cerboEditor?: EditorView }).__cerboEditor).toBe(view);
  });

  it('edits, reports the text through the binding and undoes', () => {
    const { view, state } = open({ pageKey: 'a', value: 'abc' });
    view.dispatch({ changes: { from: 3, insert: 'd' }, userEvent: 'input.type' });
    flushSync();
    expect(view.state.doc.toString()).toBe('abcd');
    expect(state.value).toBe('abcd');
    expect(undo(view)).toBe(true);
    expect(view.state.doc.toString()).toBe('abc');
  });

  it('keeps the undo history of a page across a page switch', () => {
    const { view, state } = open({ pageKey: 'a', value: 'one' });
    view.dispatch({ changes: { from: 3, insert: '!' }, userEvent: 'input.type' });
    flushSync();
    state.pageKey = 'b';
    state.value = 'two';
    flushSync();
    expect(view.state.doc.toString()).toBe('two');
    state.pageKey = 'a';
    state.value = 'one!';
    flushSync();
    expect(view.state.doc.toString()).toBe('one!');
    expect(undo(view)).toBe(true);
    expect(view.state.doc.toString()).toBe('one');
  });

  it('keeps the undo history when the editor is remounted with the same cache (Write -> Preview -> Write)', () => {
    const cache = new StateCache();
    const first = open({ pageKey: 'a', value: 'abc', cache });
    first.view.dispatch({ changes: { from: 3, insert: 'd' }, userEvent: 'input.type' });
    flushSync();
    unmount(mounted!);
    mounted = undefined;
    document.body.innerHTML = '';
    const second = open({ pageKey: 'a', value: 'abcd', cache });
    expect(second.view).not.toBe(first.view);
    expect(second.view.state.doc.toString()).toBe('abcd');
    expect(undo(second.view)).toBe(true);
    expect(second.view.state.doc.toString()).toBe('abc');
  });

  it('reports typing after a remount to the new editor, without an outside replace', () => {
    const cache = new StateCache();
    open({ pageKey: 'a', value: 'abc', cache });
    unmount(mounted!);
    mounted = undefined;
    document.body.innerHTML = '';
    const second = open({ pageKey: 'a', value: 'abc', cache });
    const outside: unknown[] = [];
    const listen = EditorView.updateListener.of((u) => {
      for (const tr of u.transactions) if (tr.docChanged && !tr.isUserEvent('input')) outside.push(tr);
    });
    second.view.dispatch({ effects: StateEffect.appendConfig.of(listen) });
    for (const ch of 'def') {
      second.view.dispatch({
        changes: { from: second.view.state.doc.length, insert: ch },
        userEvent: 'input.type',
      });
      flushSync();
    }
    expect(second.state.value).toBe('abcdef');
    expect(outside).toEqual([]);
  });

  it('takes text replaced from outside', () => {
    const { view, state } = open({ pageKey: 'a', value: 'x' });
    state.value = 'changed';
    flushSync();
    expect(view.state.doc.toString()).toBe('changed');
  });
});

describe('MarkdownEditor outside replace', () => {
  it('is not undoable and keeps the caret when the change is below it', () => {
    const { view, state } = open({ pageKey: 'a', value: 'hello\nworld' });
    view.dispatch({ selection: { anchor: 2 } });
    state.value = 'hello\nearth';
    flushSync();
    expect(view.state.doc.toString()).toBe('hello\nearth');
    expect(view.state.selection.main.head).toBe(2);
    undo(view);
    expect(view.state.doc.toString()).toBe('hello\nearth');
  });

  it('keeps the caret after the change when text is added above it', () => {
    const { view, state } = open({ pageKey: 'a', value: 'abc def' });
    view.dispatch({ selection: { anchor: 5 } });
    state.value = 'abc XX def';
    flushSync();
    expect(view.state.selection.main.head).toBe(8);
  });

  it('does not undo an outside replace over earlier typing', () => {
    const { view, state } = open({ pageKey: 'a', value: 'abc' });
    view.dispatch({ changes: { from: 3, insert: 'd' }, userEvent: 'input.type' });
    flushSync();
    state.value = 'external';
    flushSync();
    undo(view);
    expect(view.state.doc.toString()).not.toBe('abc');
  });
});

describe('StateCache', () => {
  it('keeps the 8 most recently used states', () => {
    const cache = new StateCache();
    const state = makeState('', { theme: 'light' });
    for (let i = 0; i < 9; i++) cache.set(`p${i}`, state);
    expect(cache.count).toBe(8);
    expect(cache.get('p0')).toBeUndefined();
    cache.get('p1');
    cache.set('p9', state);
    expect(cache.get('p1')).toBeDefined();
    expect(cache.get('p2')).toBeUndefined();
  });
});
