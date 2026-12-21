import { describe, expect, it } from 'vitest';
import { createVaultArgs, hasVaultSuffix, newVaultProblem, vaultFolderName, vaultSlug } from './vault-storage';

// Spec `vault-folder-name`, "Slug from the vault name": the same slug as
// `cerbo_core::vault_folder::slug`.
describe('vault folder names', () => {
  it('slugs a name as the core does', () => {
    expect(vaultSlug('My Notes')).toBe('my-notes');
    expect(vaultSlug('  Second -- Brain!! ')).toBe('second-brain');
    expect(vaultSlug('Мои заметки')).toBe('мои-заметки');
    expect(vaultSlug('笔记 137')).toBe('笔记-137');
    expect(vaultSlug('!!!')).toBeNull();
    expect(vaultFolderName('My Notes')).toBe('my-notes.cerbo');
    expect(vaultFolderName('')).toBeNull();
  });

  it('tells a .cerbo folder', () => {
    expect(hasVaultSuffix('/home/ann/notes.cerbo')).toBe(true);
    expect(hasVaultSuffix('/home/ann/notes.cerbo/')).toBe(true);
    expect(hasVaultSuffix('C:\\Users\\ann\\notes.cerbo')).toBe(true);
    expect(hasVaultSuffix('/home/ann/notes')).toBe(false);
    expect(hasVaultSuffix('/home/ann/.cerbo')).toBe(false);
  });
});

describe('New vault form', () => {
  it('wants a name with a letter or digit; the folder is optional but ends in .cerbo', () => {
    expect(newVaultProblem('  ')).toMatch(/name/);
    expect(newVaultProblem('???')).toMatch(/letter or a digit/);
    expect(newVaultProblem('Braindump')).toBeNull();
    expect(newVaultProblem('Braindump', '/home/ann/braindump')).toMatch(/\.cerbo/);
    expect(newVaultProblem('Braindump', '/home/ann/braindump.cerbo')).toBeNull();
  });

  it('sends no folder for a vault in storage', () => {
    expect(createVaultArgs(' Braindump ', '  ')).toEqual({ name: 'Braindump', path: null });
    expect(createVaultArgs('Notes', ' /home/ann/notes.cerbo ')).toEqual({ name: 'Notes', path: '/home/ann/notes.cerbo' });
  });
});
