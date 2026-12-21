/**
 * The search box's history on this device (spec `search-history`): which
 * objects were opened from search, ranked by frecency in core. The box loads
 * it when it opens and records every hit it opens; a failure only costs the
 * order, so it is logged and never shown.
 */
import { invoke } from '@tauri-apps/api/core';

/** One ranked entry, as `search_history_read` returns it. */
export interface RankedEntry {
  uuid: string;
  rank: number;
  last: number;
}

/** uuid → rank, in the history's order (best first). */
export function historyMap(entries: readonly RankedEntry[]): Map<string, number> {
  return new Map(entries.map((e) => [e.uuid, e.rank]));
}

/** The open vault's search history, best first; empty when it cannot be read. */
export async function loadSearchHistory(): Promise<Map<string, number>> {
  try {
    return historyMap(await invoke<RankedEntry[]>('search_history_read'));
  } catch (e) {
    console.warn('Could not read the search history:', e);
    return new Map();
  }
}

/** Note that `uuid` was opened from the search box. Never waits, never throws. */
export function recordSearchOpen(uuid: string): void {
  invoke('search_history_record', { uuid }).catch((e) => console.warn('Could not record the search history:', e));
}

/** Forget the open vault's search history on this device. */
export async function clearSearchHistory(): Promise<void> {
  try {
    await invoke('search_history_clear');
  } catch (e) {
    console.warn('Could not clear the search history:', e);
  }
}
