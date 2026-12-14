// Text of the "Remove from list" confirmation for vaults (VaultRemoveDialog).
// Removing only unregisters a vault; its files stay where they are.

export interface RemovableVault {
  id: string;
  name: string;
  path: string;
}

/** How many names the message lists before "and N more". */
export const NAMES_SHOWN = 5;

/** What the confirmation says will happen to `vaults`; `missing` holds the ids whose folder is gone. */
export function removeVaultMessage(vaults: RemovableVault[], missing: ReadonlySet<string>): string {
  if (vaults.length === 1) {
    const [v] = vaults;
    return missing.has(v.id)
      ? `"${v.name}" will be removed from Cerbo's list. Its folder ${v.path} no longer exists.`
      : `"${v.name}" will be removed from Cerbo's list. Its files stay in ${v.path}; Add vault brings it back.`;
  }
  const names = vaults.slice(0, NAMES_SHOWN).map((v) => `"${v.name}"`).join(', ');
  const more = vaults.length - NAMES_SHOWN;
  const list = more > 0 ? `${names} and ${more} more` : names;
  return vaults.every((v) => missing.has(v.id))
    ? `These vaults' folders no longer exist; they will be removed from Cerbo's list: ${list}.`
    : `These vaults will be removed from Cerbo's list: ${list}. Their files stay where they are.`;
}
