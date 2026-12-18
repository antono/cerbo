<script lang="ts">
  /**
   * MarkdownEditor: the Write mode. One CodeMirror `EditorView`; every page has
   * its own `EditorState` (so its own undo history), the last 8 are kept.
   * The text stays plain markdown: `value` is what `page.md` holds.
   */
  import { EditorView } from '@codemirror/view';
  import { Transaction, type Extension } from '@codemirror/state';
  import { onMount } from 'svelte';
  import { StateCache, makeState, onDocChange, themeEffect, type EditorTheme } from './markdown-editor-state.js';

  let {
    pageKey,
    value = $bindable(''),
    theme = 'light',
    extensions = [],
    cache = new StateCache(),
    onready,
  }: {
    /** Identifies the page; a new key swaps in that page's state. */
    pageKey: string;
    value?: string;
    theme?: EditorTheme;
    extensions?: Extension;
    /**
     * The states of the last pages. The owner keeps it across the Write/Preview
     * toggle (which destroys the view), so undo history survives it.
     */
    cache?: StateCache;
    onready?: (view: EditorView) => void;
  } = $props();

  let host: HTMLDivElement;
  // Not $state: a proxied view breaks CodeMirror's identity checks.
  let view: EditorView | undefined;
  let shownKey: string | undefined;
  // The text `value` and the view last agreed on: tells a change from outside
  // from an echo of typing without reading the whole document on every key.
  let known = '';

  function create(doc: string) {
    return makeState(doc, { theme, extensions });
  }

  function show(key: string, doc: string) {
    if (!view) return;
    if (shownKey !== undefined) cache.set(shownKey, view.state);
    let state = cache.get(key);
    // A page that changed on disk while it was off screen starts fresh.
    if (state && state.doc.toString() !== doc) state = undefined;
    view.setState(state ?? create(doc));
    view.dispatch({ effects: themeEffect(theme) });
    known = doc;
    shownKey = key;
  }

  onMount(() => {
    known = value;
    // A state kept by an earlier mount (Write -> Preview -> Write) keeps its undo history.
    let state = cache.get(pageKey);
    if (state && state.doc.toString() !== value) state = undefined;
    view = new EditorView({ parent: host, state: state ?? create(value) });
    onDocChange(view, (text) => {
      known = text;
      if (text !== value) value = text;
    });
    view.dispatch({ effects: themeEffect(theme) });
    view.scrollDOM.setAttribute('data-testid', 'page-editor-scroller');
    shownKey = pageKey;
    // Test hook (design D9): the e2e helpers reach the editor through it. Always
    // present: the e2e runs the normal build, and the view gives no more access
    // than the page's own DOM does.
    (window as unknown as { __cerboEditor?: EditorView }).__cerboEditor = view;
    onready?.(view);
    return () => {
      const w = window as unknown as { __cerboEditor?: EditorView };
      if (w.__cerboEditor === view) delete w.__cerboEditor;
      if (view && shownKey !== undefined) cache.set(shownKey, view.state);
      if (view) onDocChange(view, undefined);
      view?.destroy();
      view = undefined;
    };
  });

  $effect(() => {
    const key = pageKey;
    const doc = value;
    if (!view) return;
    if (key !== shownKey) {
      show(key, doc);
    } else if (doc !== known) {
      // The text was replaced from outside (reload after an external change).
      known = doc;
      // Kept out of the undo history (undo must not bring the old text back and
      // let autosave write it over the new one), and only the differing middle
      // changes, so the caret and the scroll stay where they are.
      const current = view.state.doc.toString();
      let start = 0;
      const max = Math.min(current.length, doc.length);
      while (start < max && current.charCodeAt(start) === doc.charCodeAt(start)) start++;
      let endCur = current.length;
      let endNew = doc.length;
      while (endCur > start && endNew > start && current.charCodeAt(endCur - 1) === doc.charCodeAt(endNew - 1)) {
        endCur--;
        endNew--;
      }
      view.dispatch({
        changes: { from: start, to: endCur, insert: doc.slice(start, endNew) },
        annotations: Transaction.addToHistory.of(false),
      });
    }
  });

  $effect(() => {
    const next = theme;
    view?.dispatch({ effects: themeEffect(next) });
  });
</script>

<div bind:this={host} class="markdown-editor"></div>

<style>
  .markdown-editor {
    height: 100%;
    min-height: 0;
  }
  .markdown-editor :global(.cm-editor) {
    height: 100%;
  }
</style>
