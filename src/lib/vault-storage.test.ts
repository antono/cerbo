import { describe, expect, it } from 'vitest';
import { createVaultArgs, moveOfferShown, newVaultProblem, type MoveOffer } from './vault-storage';

const offer: MoveOffer = { id: 'vault-137', from: '/home/ann/Sync/Notes', to: '/home/ann/.local/share/cerbo/vaults/vault-137' };

describe('moveOfferShown', () => {
  it('shows the offer for the open vault only', () => {
    expect(moveOfferShown(offer, 'vault-137', new Set())).toBe(true);
    expect(moveOfferShown(offer, 'other', new Set())).toBe(false);
    expect(moveOfferShown(null, 'vault-137', new Set())).toBe(false);
  });

  it('hides it after "Not now" for this launch', () => {
    // A new launch starts with an empty set, so the offer comes back.
    expect(moveOfferShown(offer, 'vault-137', new Set(['vault-137']))).toBe(false);
    expect(moveOfferShown(offer, 'vault-137', new Set(['other']))).toBe(true);
  });
});

describe('New vault form', () => {
  it('wants a name; the folder is optional', () => {
    expect(newVaultProblem('  ')).toMatch(/name/);
    expect(newVaultProblem('Braindump')).toBeNull();
  });

  it('sends no folder for a vault in storage', () => {
    expect(createVaultArgs(' Braindump ', '  ')).toEqual({ name: 'Braindump', path: null });
    expect(createVaultArgs('Notes', ' /home/ann/notes ')).toEqual({ name: 'Notes', path: '/home/ann/notes' });
  });
});
