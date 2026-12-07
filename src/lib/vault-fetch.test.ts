import { describe, expect, it } from 'vitest';
import { fetchedVaultId, notDownloadedText } from './vault-fetch';

describe('fetchedVaultId', () => {
  const vaults = [
    { id: 'own-id', path: '/p/notes' },
    { id: 'other', path: '/p/other' },
  ];

  it('opens the vault under the id of its fetched cerbo.toml', () => {
    expect(fetchedVaultId(vaults, { vault: 'own-id', path: '/p/notes', not_downloaded: [] }, 'registered')).toBe('own-id');
  });

  it('finds the vault by its folder when the answered id is not listed', () => {
    expect(fetchedVaultId(vaults, { vault: 'unknown', path: '/p/notes', not_downloaded: [] }, 'registered')).toBe('own-id');
  });

  it('falls back to the id it was opened with', () => {
    expect(fetchedVaultId([], { vault: null, path: '/x', not_downloaded: [] }, 'registered')).toBe('registered');
  });
});

describe('notDownloadedText', () => {
  it('says nothing when every attachment was downloaded', () => {
    expect(notDownloadedText(0)).toBeNull();
  });

  it('counts the attachments left for the next sync', () => {
    expect(notDownloadedText(1)).toContain('1 attachment was not downloaded');
    expect(notDownloadedText(137)).toContain('137 attachments were not downloaded');
  });
});
