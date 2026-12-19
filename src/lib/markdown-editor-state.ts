/**
 * State of the CodeMirror Write mode: one `EditorState` per page, kept in an
 * LRU so undo survives page switches. Pure CodeMirror, no Svelte.
 */
import { defaultKeymap, history, historyKeymap, indentWithTab } from '@codemirror/commands';
import { markdown, markdownKeymap, markdownLanguage } from '@codemirror/lang-markdown';
import { languages } from '@codemirror/language-data';
import { HighlightStyle, syntaxHighlighting } from '@codemirror/language';
import { Compartment, EditorState, type Extension } from '@codemirror/state';
import { EditorView, drawSelection, keymap } from '@codemirror/view';
import { tags as t } from '@lezer/highlight';
import { cerboMarkdownExtensions } from './markdown-extensions.js';
import { editorTables } from './editor-tables.js';
import { livePreview } from './live-preview.js';
import { toggleBold, toggleItalic } from './markdown-format.js';

export type EditorTheme = 'light' | 'dark';

export const LRU_SIZE = 8;

const themeCompartment = new Compartment();

export function highlight(dark: boolean) {
  const accent = dark ? '#8ab4f8' : '#1a56db';
  const muted = dark ? '#9aa0a6' : '#6b7280';
  const code = dark ? '#f78c6c' : '#c2410c';
  // Code colours follow material-theme-lighter and palenight (the preview's shiki themes).
  const c = dark
    ? { keyword: '#c792ea', string: '#c3e88d', number: '#f78c6c', fn: '#82aaff', type: '#ffcb6b', prop: '#f07178', op: '#89ddff', meta: '#ab7967', atom: '#f78c6c' }
    : { keyword: '#7c4dff', string: '#91b859', number: '#f76d47', fn: '#6182b8', type: '#b17d00', prop: '#e53935', op: '#39adb5', meta: '#ab7967', atom: '#f76d47' };
  return HighlightStyle.define(
    [
      { tag: t.heading1, fontWeight: '700', fontSize: '1.6em' },
      { tag: t.heading2, fontWeight: '700', fontSize: '1.4em' },
      { tag: t.heading3, fontWeight: '700', fontSize: '1.2em' },
      { tag: [t.heading4, t.heading5, t.heading6], fontWeight: '700' },
      { tag: t.emphasis, fontStyle: 'italic' },
      { tag: t.strong, fontWeight: '700' },
      { tag: t.strikethrough, textDecoration: 'line-through' },
      { tag: [t.link, t.url], color: accent },
      { tag: t.monospace, color: code, fontFamily: 'var(--font-mono, monospace)' },
      { tag: [t.quote, t.processingInstruction, t.contentSeparator], color: muted },
      { tag: [t.comment, t.lineComment, t.blockComment], color: muted, fontStyle: 'italic' },
      { tag: [t.keyword, t.controlKeyword, t.moduleKeyword, t.operatorKeyword, t.definitionKeyword], color: c.keyword },
      { tag: [t.string, t.special(t.string), t.regexp, t.character], color: c.string },
      { tag: [t.number, t.bool, t.null, t.atom], color: c.number },
      { tag: [t.function(t.variableName), t.function(t.propertyName), t.labelName], color: c.fn },
      { tag: [t.typeName, t.className, t.namespace, t.tagName], color: c.type },
      { tag: [t.propertyName, t.attributeName, t.definition(t.variableName)], color: c.prop },
      { tag: [t.operator, t.punctuation, t.separator, t.bracket], color: c.op },
      { tag: [t.meta, t.annotation, t.escape], color: c.meta },
    ],
    { themeType: dark ? 'dark' : 'light' }
  );
}

function themeExtension(theme: EditorTheme): Extension {
  const dark = theme === 'dark';
  return [
    EditorView.theme(
      {
        '&': { color: 'var(--fg)', backgroundColor: 'transparent', height: '100%' },
        '.cm-content': { caretColor: 'var(--primary)', fontFamily: 'inherit', padding: '2.5rem 3rem 5rem' },
        '.cm-line': { padding: '0' },
        '.cm-scroller': { overflow: 'auto', fontFamily: 'inherit', lineHeight: '1.6' },
        '&.cm-focused': { outline: 'none' },
        '.cm-cursor': { borderLeftColor: 'var(--primary)' },
        '.cm-selectionBackground, &.cm-focused > .cm-scroller > .cm-selectionLayer .cm-selectionBackground': { background: 'color-mix(in oklab, var(--primary) 25%, transparent)' },
      },
      { dark }
    ),
    syntaxHighlighting(highlight(dark)),
  ];
}

export interface StateOptions {
  theme: EditorTheme;
  /** Extra extensions, e.g. the pickers and the attachment handlers. */
  extensions?: Extension;
}

// The change callback belongs to the view that shows a state, not to the state:
// a state outlives its view in the LRU (Write -> Preview -> Write remounts the
// editor), and a callback captured in it would reach the destroyed editor.
const changeHandlers = new WeakMap<EditorView, (doc: string) => void>();

/** Calls `handler` with the whole text after every change shown in `view`; `undefined` stops it. */
export function onDocChange(view: EditorView, handler: ((doc: string) => void) | undefined) {
  if (handler) changeHandlers.set(view, handler);
  else changeHandlers.delete(view);
}

export function makeState(doc: string, options: StateOptions): EditorState {
  return EditorState.create({
    doc,
    extensions: [
      history(),
      drawSelection(),
      EditorView.lineWrapping,
      // The e2e helpers and the page editor find the input by this test id (design D9).
      EditorView.contentAttributes.of({ 'data-testid': 'page-editor-input' }),
      markdown({ base: markdownLanguage, codeLanguages: languages, extensions: cerboMarkdownExtensions }),
      // Before the default keymap: its Mod-i would select the parent syntax node.
      keymap.of([
        { key: 'Mod-b', run: toggleBold },
        { key: 'Mod-i', run: toggleItalic },
      ]),
      keymap.of([...markdownKeymap, ...historyKeymap, ...defaultKeymap, indentWithTab]),
      livePreview(),
      editorTables(),
      themeCompartment.of(themeExtension(options.theme)),
      EditorView.updateListener.of((update) => {
        if (update.docChanged) changeHandlers.get(update.view)?.(update.state.doc.toString());
      }),
      options.extensions ?? [],
    ],
  });
}

/** Effect that switches the colours of a state, also of one taken from the LRU. */
export function themeEffect(theme: EditorTheme) {
  return themeCompartment.reconfigure(themeExtension(theme));
}

/** The states of the last pages, least recently used first. */
export class StateCache {
  private states = new Map<string, EditorState>();

  constructor(private readonly size = LRU_SIZE) {}

  get(key: string): EditorState | undefined {
    const state = this.states.get(key);
    if (state) {
      this.states.delete(key);
      this.states.set(key, state);
    }
    return state;
  }

  set(key: string, state: EditorState) {
    this.states.delete(key);
    this.states.set(key, state);
    while (this.states.size > this.size) {
      this.states.delete(this.states.keys().next().value as string);
    }
  }

  delete(key: string) {
    this.states.delete(key);
  }

  get count() {
    return this.states.size;
  }
}
