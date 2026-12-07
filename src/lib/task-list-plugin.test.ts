import { describe, expect, it, vi } from 'vitest';
import { Carta } from 'carta-md';

vi.mock('@tauri-apps/api/core', () => ({ convertFileSrc: (path: string) => path }));
vi.mock('@tauri-apps/plugin-opener', () => ({ openUrl: vi.fn() }));
vi.mock('./WikilinkAutocomplete.svelte', () => ({ default: {} }));

const { previewTaskListPlugin } = await import('./wikilink-plugin');
const { toggleTaskListItemAtIndex } = await import('./task-list');

function render(markdown: string): string {
  return new Carta({ sanitizer: false, extensions: [previewTaskListPlugin()] }).renderSSR(markdown);
}

/** The `value` of every checkbox, in document order. */
function checkboxValues(html: string): string[] {
  return Array.from(html.matchAll(/<input[^>]*type="checkbox"[^>]*>/g), ([tag]) => /value="([^"]*)"/.exec(tag)?.[1] ?? '');
}

describe('previewTaskListPlugin', () => {
  it('numbers the checkboxes from zero, as toggleTaskListItemAtIndex counts', () => {
    const md = '- [ ] one\n- [x] two\n- [ ] three';
    const html = render(md);
    expect(checkboxValues(html)).toEqual(['0', '1', '2']);
    expect(toggleTaskListItemAtIndex(md, 1, false)).toBe('- [ ] one\n- [ ] two\n- [ ] three');
  });

  it('enables the checkboxes', () => {
    expect(render('- [ ] one')).not.toMatch(/<input[^>]*disabled/);
  });

  it('numbers nested items in document order', () => {
    expect(checkboxValues(render('- [ ] one\n  - [ ] nested\n- [ ] two'))).toEqual(['0', '1', '2']);
  });
});
