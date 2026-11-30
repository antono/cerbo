import { describe, expect, it } from 'vitest';
import { freeVaultName } from './vault-name';

describe('freeVaultName', () => {
  it('uses the base name when it is free', () => {
    expect(freeVaultName([])).toBe('Notes');
    expect(freeVaultName(['Work'], 'Notes')).toBe('Notes');
  });

  it('numbers a taken name from 2', () => {
    expect(freeVaultName(['Notes'])).toBe('Notes 2');
    expect(freeVaultName(['Notes', 'Notes 2', 'Notes 3'])).toBe('Notes 4');
  });

  it('fills the first free number', () => {
    expect(freeVaultName(['Notes', 'Notes 3'])).toBe('Notes 2');
  });
});
