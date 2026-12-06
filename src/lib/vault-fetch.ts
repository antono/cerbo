// The "vault data not fetched" dialog (change `add-vault-git`, task 9.6;
// spec `vault-git`, "Uninitialised submodule"): a registered vault whose
// folder is an empty submodule of a code project is not opened; the window
// says its data is not fetched and offers to fetch it. Fetching goes through
// cerboid (`vault_fetch`), which initialises only that submodule. This module
// holds the pure parts, so they can be tested without a window.

/** `vault_fetch_check`: a registered vault whose data is not fetched. */
export interface NotFetched {
  /** The vault folder, empty. */
  path: string;
  /** The code project the folder is a submodule of. */
  project: string;
}

/** `vault_fetch`: what the fetch did. */
export interface FetchedVault {
  /** The vault's id from its fetched `cerbo.toml` (the registry now holds it). */
  vault: string | null;
  /** The vault folder. */
  path: string;
  /** Attachments whose bytes could not be downloaded. */
  not_downloaded: string[];
}

/**
 * The id to open after a fetch: the fetched `cerbo.toml` gives the vault its
 * own id, which the registry takes over, so the vault is found by the id the
 * fetch answered, else by its folder, else by the id it was opened with.
 */
export function fetchedVaultId(
  vaults: { id: string; path: string }[],
  fetched: FetchedVault,
  openedAs: string,
): string {
  if (fetched.vault && vaults.some((v) => v.id === fetched.vault)) return fetched.vault;
  const byPath = vaults.find((v) => v.path === fetched.path);
  return byPath?.id ?? fetched.vault ?? openedAs;
}

/** What to tell after a fetch that left attachments not downloaded; null when none. */
export function notDownloadedText(count: number): string | null {
  if (count <= 0) return null;
  const what = count === 1 ? '1 attachment was' : `${count} attachments were`;
  return `The vault was fetched, but ${what} not downloaded; the next sync downloads them.`;
}
