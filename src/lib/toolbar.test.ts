import { describe, expect, it } from 'vitest';
import { actionById } from './actions';
import { controlTitle, parentFolder, revealedAfterFocus, shouldOpenMenu, windowTitle } from './toolbar';

describe('window title', () => {
  it('names the open page and the vault (the toolbar does not)', () => {
    expect(windowTitle('Index', 'Notes')).toBe('Index — Notes');
    expect(windowTitle(null, 'Notes')).toBe('Notes');
    expect(windowTitle(null, null)).toBe('Cerbo');
  });
});

describe('toolbar path', () => {
  it('finds the parent folder', () => {
    expect(parentFolder('Projects')).toBeNull();
    expect(parentFolder('Projects/2026')).toBe('Projects');
    expect(parentFolder('a/b/c')).toBe('a/b');
  });
});

describe('toolbar tooltips', () => {
  it('leaves the hotkey out in a mobile build', () => {
    expect(controlTitle('New note', actionById('page.new').hotkey, false, true)).toBe('New note');
  });

  it('names the action and its hotkey', () => {
    expect(controlTitle('New note', actionById('page.new').hotkey, false)).toBe('New note (Ctrl+N)');
    expect(controlTitle('Hide page tree', actionById('panel.left').hotkey, false)).toBe('Hide page tree (Ctrl+\\)');
    expect(controlTitle('Show right panel', actionById('panel.right').hotkey, false)).toBe(
      'Show right panel (Ctrl+Shift+\\)',
    );
    expect(controlTitle('New note', actionById('page.new').hotkey, true)).toBe('New note (⌘+N)');
  });

  it('is the bare name without a hotkey', () => {
    expect(controlTitle('Copy link')).toBe('Copy link');
  });
});

describe('toolbar menu button', () => {
  it('opens when no menu just closed', () => {
    expect(shouldOpenMenu('more', null, 1000)).toBe(true);
  });

  it('stays closed when its own menu closed on this press', () => {
    expect(shouldOpenMenu('more', { kind: 'more', at: 990 }, 1000)).toBe(false);
  });

  it('opens when another menu closed, or long ago', () => {
    expect(shouldOpenMenu('more', { kind: 'page', at: 990 }, 1000)).toBe(true);
    expect(shouldOpenMenu('more', { kind: 'more', at: 137 }, 1000)).toBe(true);
  });
});

describe('revealed folder selection', () => {
  it('stays while its own row has focus', () => {
    expect(revealedAfterFocus('Projects', 'f:Projects')).toBe('Projects');
  });

  it('clears when focus moves to another row', () => {
    expect(revealedAfterFocus('Projects', 'f:Archive')).toBeNull();
    expect(revealedAfterFocus('Projects', 'p:page-137')).toBeNull();
    expect(revealedAfterFocus('Projects', 'f:Projects/2026')).toBeNull();
  });

  it('keeps it when focus is not on a row', () => {
    expect(revealedAfterFocus('Projects', null)).toBe('Projects');
    expect(revealedAfterFocus(null, 'f:Projects')).toBeNull();
  });
});
