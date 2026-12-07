import { describe, expect, it } from 'vitest';
import { buildPageContentDiff, buildPageDiffData, buildPageDiffFile, decideExternalPageChange, loadPageDiffData, loadPageDiffFile, logPageContentDiff, pageChangeKey, shouldSkipExternalPageChange, shouldIgnoreUnchangedPageChange } from './page-sync';

describe('page-sync', () => {
  it('reloads when nothing is unsaved and prompts for unsaved edits, in either mode', () => {
    for (const editorTab of ['write', 'preview'] as const) {
      expect(decideExternalPageChange({ currentSlug: 'notes', changedSlug: 'notes', editorTab, dirty: false })).toBe('reload');
      expect(decideExternalPageChange({ currentSlug: 'notes', changedSlug: 'notes', editorTab, dirty: true })).toBe('prompt');
    }
  });

  it('ignores changes to other pages', () => {
    expect(decideExternalPageChange({ currentSlug: 'notes', changedSlug: 'other', editorTab: 'write', dirty: true })).toBe('ignore');
    expect(decideExternalPageChange({ currentSlug: null, changedSlug: 'notes', editorTab: 'write', dirty: true })).toBe('ignore');
  });

  it('skips a change event only while the file holds what the editor wrote', () => {
    const key = pageChangeKey('vault-1', '0b5a4c6e-0000-4000-8000-000000000137');
    const other = pageChangeKey('vault-1', '0b5a4c6e-0000-4000-8000-000000000138');
    const ownWrite = { key, content: 'draft 137' };
    expect(shouldSkipExternalPageChange(key, 'draft 137', ownWrite)).toBe(true);
    // Every later event of the same write is skipped too, not only the next one.
    expect(shouldSkipExternalPageChange(key, 'draft 137', ownWrite)).toBe(true);
    // An outside write that came in the same debounced event is not.
    expect(shouldSkipExternalPageChange(key, 'outside 137', ownWrite)).toBe(false);
    expect(shouldSkipExternalPageChange(other, 'draft 137', ownWrite)).toBe(false);
    expect(shouldSkipExternalPageChange(key, 'draft 137', null)).toBe(false);
  });

  it('ignores filesystem events when disk content matches the editor', () => {
    expect(shouldIgnoreUnchangedPageChange('same', 'same')).toBe(true);
    expect(shouldIgnoreUnchangedPageChange('same', 'different')).toBe(false);
  });

  it('builds a simple diff for debug logging', () => {
    const diff = buildPageContentDiff('a\nb', 'a\nc');
    expect(diff).toContain('--- a/page.md');
    expect(diff).toContain('+++ b/page.md');
    expect(diff).toContain('-b');
    expect(diff).toContain('+c');
  });

  it('builds diff data for the preview view', () => {
    const diffData = buildPageDiffData('a\nb', 'a\nc', 'notes/page.md');
    expect(diffData?.oldFile.fileName).toBe('notes/page.md');
    expect(diffData?.newFile.content).toBe('a\nc');
    expect(diffData?.hunks[0]).toContain('--- a/notes/page.md');
  });

  it('loads diff data from the latest disk content', async () => {
    const diffData = await loadPageDiffData(async () => 'latest disk', 'current draft', 'notes/page.md');
    expect(diffData?.newFile.content).toBe('latest disk');
    expect(diffData?.oldFile.content).toBe('current draft');
  });

  it('loads a diff file from the latest disk content', async () => {
    const diffFile = await loadPageDiffFile(async () => 'latest disk', 'current draft', 'notes/page.md');
    expect(diffFile).toBeTruthy();
  });

  it('builds a diff file for the preview view', () => {
    expect(buildPageDiffFile('a\nb', 'a\nc', 'notes/page.md')).toBeTruthy();
  });

  it('emits a grouped console diff', () => {
    const groupCollapsed = console.groupCollapsed;
    const groupEnd = console.groupEnd;
    const log = console.log;
    const calls: Array<Array<unknown>> = [];
    console.groupCollapsed = ((...args: unknown[]) => calls.push(args)) as typeof console.groupCollapsed;
    console.groupEnd = (() => calls.push(['end'])) as typeof console.groupEnd;
    console.log = ((...args: unknown[]) => calls.push(args)) as typeof console.log;

    logPageContentDiff('label', 'a\nb', 'a\nc');

    console.groupCollapsed = groupCollapsed;
    console.groupEnd = groupEnd;
    console.log = log;

    expect(String(calls[0][0])).toContain('label');
    expect(calls.some((args) => String(args[0]).includes('--- a/page.md'))).toBe(true);
    expect(calls.some((args) => String(args[0]).includes('+++ b/page.md'))).toBe(true);
    expect(calls.some((args) => String(args[0]).includes('-b'))).toBe(true);
    expect(calls.some((args) => String(args[0]).includes('+c'))).toBe(true);
  });
});
