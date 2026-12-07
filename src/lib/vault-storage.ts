/**
 * Cerbo's vault storage in the desktop app (spec `vault-storage`; change
 * `add-vault-storage`, group 3): the New vault form, and the offer to move a
 * vault that lives outside storage into it (design D5), as plain functions
 * the components and the store share, so they can be tested without a window.
 */

/** `vault_move_offer`: the vault's folder now and where the move puts it. */
export interface MoveOffer {
  id: string;
  from: string;
  /** `<storage>/<id>`. */
  to: string;
}

/** `vault_move`: what the move did. */
export interface MoveReport {
  id: string;
  from: string;
  to: string;
  method: 'rename' | 'copy';
  resumed: boolean;
  active: boolean;
}

/**
 * `vault_move_pending`: a move cut short (`move.toml`). Until it is finished
 * the registry may still name the old, now missing folder; "Finish move"
 * reruns the move, which finishes it.
 */
export interface PendingMove {
  id: string;
  from: string;
  to: string;
  state: 'renaming' | 'copying' | 'copied' | 'placed' | 'registered';
}

export type MoveOfferAnswer = 'move' | 'notNow' | 'never';

/**
 * Whether the move offer shows: there is one for the open vault, and "Not
 * now" was not answered for it since this launch ("Never" is remembered by
 * the backend, which then makes no offer).
 */
export function moveOfferShown(offer: MoveOffer | null, activeVaultId: string | null, notNow: ReadonlySet<string>): boolean {
  return offer !== null && offer.id === activeVaultId && !notNow.has(offer.id);
}

/** Why the New vault form cannot be sent yet, or `null`. The folder is optional. */
export function newVaultProblem(name: string): string | null {
  return name.trim() ? null : 'Enter a name for the vault.';
}

/** What `vault_create` gets: a trimmed name, and `null` for "into storage". */
export function createVaultArgs(name: string, path: string): { name: string; path: string | null } {
  return { name: name.trim(), path: path.trim() || null };
}
