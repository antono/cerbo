// @vitest-environment jsdom
import { EditorState, Text } from '@codemirror/state';
import { EditorView } from '@codemirror/view';
import { history, undo } from '@codemirror/commands';
import { afterEach, describe, expect, it } from 'vitest';
import { createFenceMemo } from './link-picker';
import {
  createPickerBridge,
  detectPicker,
  docSource,
  searchEmoji,
  searchPrefixes,
  type PickerHost,
} from './editor-pickers';

function detect(text: string, memo = createFenceMemo()) {
  return detectPicker(docSource(Text.of(text.split('\n'))), text.length, memo);
}

describe('detectPicker', () => {
  it('finds the link triggers on a CodeMirror document', () => {
    expect(detect('See [Ind')).toEqual({ kind: 'link', start: 4, query: 'Ind' });
    expect(detect('[[Ind')).toEqual({ kind: 'wikilink', start: 0, query: 'Ind' });
    expect(detect('- ')).toBeNull();
  });

  it('does not open in a fenced block or in code, also with lines above', () => {
    expect(detect('```\n[')).toBeNull();
    expect(detect('```\ncode\n```\n[')).toMatchObject({ kind: 'link' });
    expect(detect('`code [')).toBeNull();
  });

  it('finds an emoji shortcode of two or more characters', () => {
    expect(detect('hi :smi')).toEqual({ kind: 'emoji', start: 3, query: 'smi' });
    expect(detect(':+1')).toMatchObject({ kind: 'emoji', query: '+1' });
    expect(detect(':sm')).toMatchObject({ kind: 'emoji', query: 'sm' });
    expect(detect('a :s')).toBeNull();
  });

  it('keeps times, URLs, code and fences out of the emoji picker', () => {
    expect(detect('at 10:30')).toBeNull();
    expect(detect('see https://example')).toBeNull();
    expect(detect('`:smi')).toBeNull();
    expect(detect('```\n:smi')).toBeNull();
  });

  it('finds the prefix of a mention', () => {
    expect(detect('[Berlin]{')).toEqual({ kind: 'mention', start: 9, query: '' });
    expect(detect('x [Berlin]{sch')).toEqual({ kind: 'mention', start: 11, query: 'sch' });
    // Once the colon is typed the prefix is done.
    expect(detect('[Berlin]{schema:')).toBeNull();
    expect(detect('{sch')).toBeNull();
  });
});

describe('searchEmoji', () => {
  const defs = { smile: 'A', smiley: 'B', sweat_smile: 'C', joy: 'D' };
  it('lists names that start with the query before names that contain it', () => {
    expect(searchEmoji(defs, 'smi').map((e) => e.name)).toEqual(['smile', 'smiley', 'sweat_smile']);
  });
  it('lists nothing for an empty query', () => {
    expect(searchEmoji(defs, '')).toEqual([]);
  });
});

describe('searchPrefixes', () => {
  const prefixes = { schema: 'https://schema.org/', foaf: 'http://xmlns.com/foaf/0.1/', dcterms: 'x' };
  it('lists all prefixes for an empty query, sorted', () => {
    expect(searchPrefixes(prefixes, '').map((p) => p.prefix)).toEqual(['dcterms', 'foaf', 'schema']);
  });
  it('filters by what was typed', () => {
    expect(searchPrefixes(prefixes, 'sch')).toEqual([{ prefix: 'schema', namespace: 'https://schema.org/' }]);
  });
});

describe('createPickerBridge', () => {
  let view: EditorView | undefined;
  afterEach(() => {
    view?.destroy();
    view = undefined;
  });

  function mountWith(host: Partial<PickerHost>) {
    const bridge = createPickerBridge();
    bridge.host = { sync() {}, forgetFence() {}, key: () => false, blur() {}, ...host };
    view = new EditorView({
      parent: document.body,
      state: EditorState.create({ doc: '', extensions: [history(), bridge.extension] }),
    });
    return view;
  }

  it('reports typing to the host as typed and the caret moving as not typed', () => {
    const calls: boolean[] = [];
    const v = mountWith({ sync: (_v, typed) => calls.push(typed) });
    v.dispatch({ changes: { from: 0, insert: 'ab' }, userEvent: 'input.type' });
    v.dispatch({ selection: { anchor: 0 } });
    v.dispatch({ changes: { from: 0, insert: 'x' } });
    expect(calls).toEqual([true, false, false]);
  });

  it('does not report an insertion by the picker as typing', () => {
    const calls: boolean[] = [];
    const v = mountWith({ sync: (_v, typed) => calls.push(typed) });
    v.dispatch({ changes: { from: 0, insert: '[a](b)' }, userEvent: 'input.complete' });
    expect(calls).toEqual([false]);
  });

  it('passes the picker keys to the host before the editor handles them', () => {
    const keys: string[] = [];
    const v = mountWith({ key: (_v, k) => (keys.push(k), true) });
    for (const key of ['ArrowDown', 'ArrowUp', 'Enter', 'Tab', 'Escape']) {
      v.contentDOM.dispatchEvent(new KeyboardEvent('keydown', { key, bubbles: true, cancelable: true }));
    }
    expect(keys).toEqual(['down', 'up', 'accept', 'accept', 'dismiss']);
  });

  it('keeps an insertion as one undo step', () => {
    const v = mountWith({});
    v.dispatch({ changes: { from: 0, insert: 'See [In' }, userEvent: 'input.type' });
    v.dispatch({
      changes: { from: 4, to: 7, insert: '[Index](cerbo:///137)' },
      selection: { anchor: 25 },
      userEvent: 'input.complete',
    });
    expect(v.state.doc.toString()).toBe('See [Index](cerbo:///137)');
    undo(v);
    expect(v.state.doc.toString()).toBe('See [In');
  });

  it('tells the host when text changes above the caret line', () => {
    let forgot = 0;
    const v = mountWith({ forgetFence: () => forgot++ });
    v.dispatch({ changes: { from: 0, insert: 'a\nb' }, selection: { anchor: 3 }, userEvent: 'input.type' });
    forgot = 0;
    // An edit on the caret's own line leaves the answer alone.
    v.dispatch({ changes: { from: 3, insert: 'c' }, userEvent: 'input.type' });
    expect(forgot).toBe(0);
    v.dispatch({ changes: { from: 0, insert: '```' }, userEvent: 'input.type' });
    expect(forgot).toBe(1);
  });
});
