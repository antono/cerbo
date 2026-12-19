// @vitest-environment jsdom
import { EditorState } from '@codemirror/state';
import { EditorView } from '@codemirror/view';
import { afterEach, describe, expect, it } from 'vitest';
import { toggleBold, toggleItalic, toggleBullet, insertLink } from './markdown-format';

const views: EditorView[] = [];
afterEach(() => views.splice(0).forEach((v) => v.destroy()));

function view(doc: string, from: number, to = from) {
  const v = new EditorView({ state: EditorState.create({ doc, selection: { anchor: from, head: to } }) });
  views.push(v);
  return v;
}

describe('markdown-format', () => {
  it('wraps and unwraps a selection in bold', () => {
    const v = view('a word b', 2, 6);
    toggleBold(v);
    expect(v.state.doc.toString()).toBe('a **word** b');
    toggleBold(v);
    expect(v.state.doc.toString()).toBe('a word b');
  });
  it('puts the caret between empty italic marks', () => {
    const v = view('x', 1);
    toggleItalic(v);
    expect(v.state.doc.toString()).toBe('x**');
    expect(v.state.selection.main.head).toBe(2);
  });
  it('toggles a list prefix on every touched line', () => {
    const v = view('a\nb', 0, 3);
    toggleBullet(v);
    expect(v.state.doc.toString()).toBe('- a\n- b');
    toggleBullet(v);
    expect(v.state.doc.toString()).toBe('a\nb');
  });
  it('makes a link with the caret in the parentheses', () => {
    const v = view('see', 0, 3);
    insertLink(v);
    expect(v.state.doc.toString()).toBe('[see]()');
    expect(v.state.selection.main.head).toBe(6);
  });
});
