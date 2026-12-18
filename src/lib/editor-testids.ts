/**
 * Test hooks on the editor's DOM. Carta's `MarkdownEditor` takes no attributes
 * for its inner elements, so they are set here, as they mount and remount
 * (tab switch, plain input swap). The e2e specs reach the editor only through
 * these `data-testid`s, so the editor behind them can change.
 */
const PARTS: { selector: string; testid: string }[] = [
  { selector: '.carta-input textarea', testid: 'page-editor-input' },
  { selector: '.carta-input', testid: 'page-editor-scroller' },
  { selector: '.carta-renderer', testid: 'page-preview' },
  { selector: '.carta-toolbar button[aria-label="Bold"]', testid: 'page-editor-bold' },
];

/** Popups Carta moves to `<body>` next to the caret. */
function tagPortals() {
  const picker = document.querySelector('body > .carta-emoji');
  if (picker && picker.getAttribute('data-testid') !== 'page-emoji-picker') {
    picker.setAttribute('data-testid', 'page-emoji-picker');
  }
}

function tag(root: HTMLElement) {
  for (const { selector, testid } of PARTS) {
    const el = root.querySelector(selector);
    if (el && el.getAttribute('data-testid') !== testid) el.setAttribute('data-testid', testid);
  }
  const input = root.querySelector('[data-testid="page-editor-input"]');
  if (input) {
    const mode = input.classList.contains('carta-plain-input') ? 'plain' : 'overlay';
    if (input.getAttribute('data-input-mode') !== mode) input.setAttribute('data-input-mode', mode);
  }
}

/** Svelte action: keeps the test hooks on the editor parts inside `root`. */
export function editorTestIds(root: HTMLElement) {
  tag(root);
  const observer = new MutationObserver(() => tag(root));
  observer.observe(root, { childList: true, subtree: true });
  const portals = new MutationObserver(tagPortals);
  portals.observe(document.body, { childList: true });
  return {
    destroy: () => {
      observer.disconnect();
      portals.disconnect();
    },
  };
}
