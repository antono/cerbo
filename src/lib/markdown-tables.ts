/**
 * Tables in rendered markdown: notes' preview and the agent's messages.
 *
 * Each `<table>` is wrapped in a box that scrolls sideways only when the table
 * is wider than the page. While part of it is hidden, a shadow on that edge
 * says so. Clicking (or Enter on) a column header sorts the rows by that
 * column with `tablesort`: only the rendered rows move, the markdown source is
 * never touched, and the next render shows the source order again.
 */

import Tablesort from 'tablesort';

export const TABLE_CLASS = 'md-table';
export const SCROLL_CLASS = 'md-table-scroll';

const collator = new Intl.Collator(undefined, { numeric: true, sensitivity: 'base' });

const CURRENCY = '$€£¥₽₴';
const NUMBER = new RegExp(
  `^([-+−]?)[${CURRENCY}]?\\s*(\\d[\\d\\s\\u00a0\\u202f',.]*)\\s*[${CURRENCY}%]?$`,
);

/**
 * The number a cell shows, or null when it is no plain number. Accepts a sign,
 * a currency sign or a percent, digit groups split by spaces, `'` or commas,
 * and a decimal point or a decimal comma (`1,5`, `1 234,50`, `1,234.50`).
 */
export function parseCellNumber(text: string): number | null {
  const m = NUMBER.exec(text.trim());
  if (!m) return null;
  let digits = m[2].replace(/[\s  ']/g, '');
  if (digits.includes(',') && digits.includes('.')) {
    // The later separator is the decimal one.
    digits = digits.lastIndexOf(',') > digits.lastIndexOf('.')
      ? digits.replace(/\./g, '').replace(',', '.')
      : digits.replace(/,/g, '');
  } else if (digits.includes(',')) {
    // `1,234,567` and `1,234` group thousands; `1,5` is a decimal comma.
    digits = /^\d{1,3}(,\d{3})+$/.test(digits) ? digits.replace(/,/g, '') : digits.replace(',', '.');
  }
  if (!/^\d+(\.\d+)?$/.test(digits)) return null;
  const n = Number(digits);
  return m[1] === '-' || m[1] === '−' ? -n : n;
}

/** Ascending order of two cell texts: numbers by value, text in natural order (`a2` before `a10`). */
export function compareCells(a: string, b: string): number {
  const x = parseCellNumber(a);
  const y = parseCellNumber(b);
  if (x !== null && y !== null) return x - y;
  // Empty cells after filled ones.
  const ea = a.trim() === '';
  const eb = b.trim() === '';
  if (ea !== eb) return ea ? 1 : -1;
  return collator.compare(a.trim(), b.trim());
}

// One sort for every column: `compareCells` already tells numbers from text.
// tablesort's sort functions order descending (it negates them for ascending).
Tablesort.extend('cerbo', () => true, (a, b) => compareCells(b, a));

/** Shows which edges of a wrapped table hide part of it. */
function updateEdges(scroll: HTMLElement) {
  const box = scroll.parentElement;
  if (!box) return;
  const hidden = scroll.scrollWidth - scroll.clientWidth;
  // Right-to-left text scrolls into negative scrollLeft.
  const left = Math.abs(scroll.scrollLeft);
  box.toggleAttribute('data-overflow-start', hidden > 1 && left > 1);
  box.toggleAttribute('data-overflow-end', hidden > 1 && left < hidden - 1);
}

function onScroll(e: Event) {
  updateEdges(e.currentTarget as HTMLElement);
}

/** Wraps and makes sortable every table in `root` not handled yet. Returns whether any was. */
export function enhanceTables(root: HTMLElement): boolean {
  let changed = false;
  for (const table of root.querySelectorAll('table')) {
    if (table.parentElement?.classList.contains(SCROLL_CLASS)) continue;
    const box = document.createElement('div');
    box.className = TABLE_CLASS;
    const scroll = document.createElement('div');
    scroll.className = SCROLL_CLASS;
    // Reachable by keyboard: arrow keys scroll a wide table.
    scroll.tabIndex = 0;
    table.replaceWith(box);
    scroll.append(table);
    box.append(scroll);
    scroll.addEventListener('scroll', onScroll, { passive: true });
    if (table.tHead?.rows.length && table.tBodies[0]?.rows.length) {
      try {
        new Tablesort(table);
      } catch (e) {
        console.error('[markdown-tables]', e);
      }
    }
    changed = true;
  }
  return changed;
}

/**
 * Enhances the tables in `root` now and again whenever its HTML is replaced,
 * and keeps the edge shadows right as the tables or the page change size.
 */
export function observeTables(root: HTMLElement): () => void {
  const sizes = new ResizeObserver((entries) => {
    for (const entry of entries) {
      const el = entry.target as HTMLElement;
      const scroll = el.classList.contains(SCROLL_CLASS) ? el : el.closest<HTMLElement>(`.${SCROLL_CLASS}`);
      if (scroll) updateEdges(scroll);
    }
  });
  const watchSizes = () => {
    sizes.disconnect();
    for (const scroll of root.querySelectorAll<HTMLElement>(`.${SCROLL_CLASS}`)) {
      sizes.observe(scroll);
      const table = scroll.querySelector('table');
      if (table) sizes.observe(table);
      updateEdges(scroll);
    }
  };
  const run = () => {
    if (enhanceTables(root)) watchSizes();
  };
  // At once, not on the next frame: the wrapped table is in place before paint.
  const content = new MutationObserver(run);
  content.observe(root, { childList: true, subtree: true });
  run();
  return () => {
    content.disconnect();
    sizes.disconnect();
  };
}

/** Svelte action form of `observeTables`. */
export function markdownTables(node: HTMLElement) {
  return { destroy: observeTables(node) };
}
