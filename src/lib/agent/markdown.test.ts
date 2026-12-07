import { describe, expect, it, vi } from 'vitest';

vi.mock('@tauri-apps/plugin-opener', () => ({ openUrl: vi.fn() }));

const { linkTarget } = await import('./markdown');

const UUID = '0b5e7f2a-1c3d-4e5f-8a9b-0c1d2e3f4a5b';
const VAULT = '7d1e2f3a-4b5c-4d6e-8f70-819a2b3c4d5e';
const OTHER = 'aaaaaaaa-bbbb-4ccc-8ddd-eeeeeeeeeeee';

describe('linkTarget', () => {
  it('opens web and mail links outside the app', () => {
    expect(linkTarget('https://example.com/137', VAULT)).toEqual({ kind: 'external', url: 'https://example.com/137' });
    expect(linkTarget('mailto:a@b.c', VAULT).kind).toBe('external');
  });

  it('opens objects of this vault, relative or absolute', () => {
    expect(linkTarget(`cerbo:///${UUID}`, VAULT)).toEqual({ kind: 'object', vault: null, uuid: UUID });
    expect(linkTarget(`cerbo://${VAULT}/${UUID}`, VAULT)).toEqual({ kind: 'object', vault: null, uuid: UUID });
  });

  it('opens the vocabulary of a term', () => {
    expect(linkTarget(`cerbo:///${UUID}#Recipe`, VAULT)).toEqual({ kind: 'object', vault: null, uuid: UUID });
  });

  it('names the vault of an object in another vault', () => {
    expect(linkTarget(`cerbo://${OTHER}/${UUID}`, VAULT)).toEqual({ kind: 'object', vault: OTHER, uuid: UUID });
  });

  it('does nothing for system URIs, relative paths and javascript', () => {
    expect(linkTarget('cerbo://system/guide/usage', VAULT).kind).toBe('none');
    expect(linkTarget('notes/page.md', VAULT).kind).toBe('none');
    expect(linkTarget('javascript:alert(137)', VAULT).kind).toBe('none');
    expect(linkTarget(null, VAULT).kind).toBe('none');
  });

  it('scrolls to anchors', () => {
    expect(linkTarget('#top', VAULT)).toEqual({ kind: 'anchor', id: 'top' });
  });
});
