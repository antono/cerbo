/**
 * Temporary objects (spec `temporary-objects`): objects an agent made outside
 * the vault to show a detailed answer. The pure part: the daemon's event, and
 * how the window's lists hold them.
 *
 * A temporary object is added to the lists that look objects up by UUID
 * (`app.pages`, `app.vaultObjects`), so the toolbar, the editor and the
 * viewers treat it as any object; it is never in the tree's list, and
 * `withoutTemporary` takes it out of what search and autocomplete offer.
 */

/** One temporary object of a vault, as `temporary_list` returns it. */
export interface TemporaryObject {
  uuid: string;
  title: string;
  objectType: string;
  virtualPath: string | null;
}

/** A temporary object in the quit dialog: whose vault, and whether it was saved there. */
export interface UnsavedTemporary extends TemporaryObject {
  vaultId: string;
  /** The vault's name, when it is not the open vault. */
  vaultName: string | null;
  saved: boolean;
  /** Why saving it failed, to show beside it. */
  error: string | null;
}

export type TemporaryChange = 'created' | 'changed' | 'saved' | 'removed';

/** The daemon's `temporary_changed` event. */
export interface TemporaryChangedEvent {
  kind: 'temporary_changed';
  vault: string;
  object: string;
  change: TemporaryChange;
}

export function isTemporaryChangedEvent(x: unknown): x is TemporaryChangedEvent {
  if (typeof x !== 'object' || x === null) return false;
  const e = x as Record<string, unknown>;
  return (
    e.kind === 'temporary_changed' &&
    typeof e.vault === 'string' &&
    typeof e.object === 'string' &&
    (e.change === 'created' || e.change === 'changed' || e.change === 'saved' || e.change === 'removed')
  );
}

/** The vault's pages followed by the temporary notes, for lookups by UUID. */
export function pagesWithTemporary<P extends { uuid: string }>(
  pages: readonly P[],
  temporary: readonly TemporaryObject[],
): (P | { uuid: string; title: string; virtualPath: string | null })[] {
  const known = new Set(pages.map((p) => p.uuid));
  const notes = temporary
    .filter((t) => t.objectType === 'Note' && !known.has(t.uuid))
    .map((t) => ({ uuid: t.uuid, title: t.title, virtualPath: t.virtualPath }));
  return [...pages, ...notes];
}

/** The vault's objects followed by the temporary ones, for lookups by UUID. */
export function objectsWithTemporary<O extends { uuid: string }>(
  objects: readonly O[],
  temporary: readonly TemporaryObject[],
): (O | { uuid: string; title: string; objectType: string })[] {
  const known = new Set(objects.map((o) => o.uuid));
  const extra = temporary
    .filter((t) => !known.has(t.uuid))
    .map((t) => ({ uuid: t.uuid, title: t.title, objectType: t.objectType }));
  return [...objects, ...extra];
}

/** `list` without the temporary objects: what search and autocomplete offer. */
export function withoutTemporary<T extends { uuid: string }>(list: readonly T[], temporary: readonly TemporaryObject[]): T[] {
  if (temporary.length === 0) return [...list];
  const hidden = new Set(temporary.map((t) => t.uuid));
  return list.filter((item) => !hidden.has(item.uuid));
}

/** What the open object is called in the bar and the dialogs: "note", "database", "canvas". */
export function temporaryKind(objectType: string): string {
  switch (objectType) {
    case 'Database':
      return 'database';
    case 'Canvas':
      return 'canvas';
    default:
      return 'note';
  }
}

/** The texts of the bar over a temporary object and of its dialogs. */
export const TEMPORARY_TEXT = {
  section: 'Temporary',
  bar: (kind: string) => `Temporary ${kind}`,
  barNote: 'It is not in your vault and is deleted when Cerbo closes.',
  save: 'Save to Vault',
  saving: 'Saving…',
  saved: 'Saved',
  discard: 'Discard',
  discardTitle: 'Discard temporary object?',
  discardMessage: (title: string) => `“${title}” is deleted at once. It was never in your vault, so it cannot be restored.`,
  gone: 'This temporary object is gone: it was deleted when Cerbo closed.',
  quitNote: (count: number) =>
    count === 1
      ? 'One temporary object was not saved and will be deleted:'
      : `${count} temporary objects were not saved and will be deleted:`,
} as const;

/** The unsaved temporary objects the quit dialog lists: those not saved from it. */
export function unsavedCount(list: readonly UnsavedTemporary[]): number {
  return list.filter((t) => !t.saved).length;
}
