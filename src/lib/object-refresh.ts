/**
 * Reload the vault object list when the preview meets an object it does not
 * know yet: an Attachment added by `cerbo attachment add`, an MCP agent or an
 * import while the app is open, or a drop whose reload has not finished.
 *
 * Misses within `delayMs` share one reload. Each uuid asks at most once until
 * `reset` (a page change): an object that is really gone does not reload the
 * list on every render.
 */
export function createUnknownObjectRefresher(options: {
  reload: () => Promise<void>;
  /** Called after each reload, with the uuids it was for. */
  onReloaded: (uuids: string[]) => void;
  delayMs?: number;
}) {
  const delayMs = options.delayMs ?? 150;
  const asked = new Set<string>();
  let pending: string[] = [];
  let timer: ReturnType<typeof setTimeout> | null = null;
  let generation = 0;

  async function flush(): Promise<void> {
    timer = null;
    const uuids = pending;
    pending = [];
    const mine = generation;
    try {
      await options.reload();
    } catch {
      return;
    }
    if (mine === generation) options.onReloaded(uuids);
  }

  return {
    /** The preview rendered `uuid` without a file. */
    miss(uuid: string): void {
      if (asked.has(uuid)) return;
      asked.add(uuid);
      pending.push(uuid);
      timer ??= setTimeout(() => void flush(), delayMs);
    },
    /** Forget what was asked, and drop a reload still waiting. */
    reset(): void {
      generation += 1;
      asked.clear();
      pending = [];
      if (timer) clearTimeout(timer);
      timer = null;
    },
  };
}

/** The daemon's `page_changed` event (an object's files changed on disk). */
export interface PageChangedEvent {
  kind: 'page_changed';
  vault: string;
  page: string;
  change: string;
  origin: string;
}

export function isPageChangedEvent(x: unknown): x is PageChangedEvent {
  if (typeof x !== 'object' || x === null) return false;
  const e = x as Record<string, unknown>;
  return e.kind === 'page_changed' && typeof e.vault === 'string' && typeof e.page === 'string';
}

/**
 * Whether `event` changed an Attachment of the open vault that the object
 * list shows as not downloaded: a sync the desktop did not start (an agent's
 * `git_sync`, `cerbo git sync`) may have brought its bytes, so the list and
 * the attachment panel must be read again (spec `vault-git-lfs`, "Missing
 * attachment content": not downloaded only while the bytes are missing).
 */
export function changesNotDownloadedAttachment(
  event: unknown,
  activeVaultId: string | null,
  objects: readonly { uuid: string; objectType: string; notDownloaded?: boolean }[],
): boolean {
  if (!isPageChangedEvent(event) || !activeVaultId || event.vault !== activeVaultId) return false;
  const page = event.page.toLowerCase();
  return objects.some((o) => o.uuid.toLowerCase() === page && o.objectType === 'Attachment' && o.notDownloaded === true);
}
