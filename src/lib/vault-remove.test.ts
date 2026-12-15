import { describe, expect, it } from 'vitest';
import { NAMES_SHOWN, removeVaultMessage } from './vault-remove';

const vault = (n: number) => ({ id: `id-${n}`, name: `Vault ${n}`, path: `/vaults/${n}` });

describe('removeVaultMessage', () => {
  it('says the files of one vault stay', () => {
    const text = removeVaultMessage([vault(137)], new Set());
    expect(text).toContain('"Vault 137"');
    expect(text).toContain('Its files stay in /vaults/137');
  });

  it('says a missing vault has no folder', () => {
    expect(removeVaultMessage([vault(137)], new Set(['id-137']))).toContain('/vaults/137 no longer exists');
  });

  it('lists missing vaults, then counts the rest', () => {
    const vaults = Array.from({ length: NAMES_SHOWN + 2 }, (_, i) => vault(i));
    const text = removeVaultMessage(vaults, new Set(vaults.map((v) => v.id)));
    expect(text).toContain("folders no longer exist");
    expect(text).toContain('"Vault 0"');
    expect(text).not.toContain(`"Vault ${NAMES_SHOWN}"`);
    expect(text).toContain('and 2 more');
  });
});
