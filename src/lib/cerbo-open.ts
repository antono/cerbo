/**
 * What opening a Cerbo object means, by what kind of object it is. Shared by
 * links in pages and links in the agent's replies, so both open a page, an
 * attachment, a view or an object with a viewer the same way.
 */

export type OpenTarget =
  /** An object with a `page.md` shown in the editor (a page or an agent memory). */
  | { kind: 'page'; uuid: string }
  /** An object a viewer plugin shows in the editor area (spec: `viewers/`). */
  | { kind: 'viewer'; uuid: string; viewer: string }
  /** A binary file: opened in the system's default application. */
  | { kind: 'attachment'; uuid: string; title: string }
  /** An alternative sidebar tree: shown in the sidebar. */
  | { kind: 'view'; uuid: string }
  /** Nothing of this vault has that UUID. */
  | { kind: 'missing'; uuid: string };

export interface OpenSources {
  pages: readonly { uuid: string }[];
  objects: readonly { uuid: string; title: string; objectType: string; file?: string | null }[];
  views: readonly { uuid: string }[];
  /** The id of the viewer plugin that shows an object, or null when none does. */
  viewerFor?: (object: { uuid: string; title: string; objectType: string; file?: string | null }) => string | null;
}

/** Decide how to open object `uuid` of the open vault. */
export function openTarget(uuid: string, sources: OpenSources): OpenTarget {
  const id = uuid.toLowerCase();
  if (sources.pages.some((p) => p.uuid === id)) return { kind: 'page', uuid: id };
  const object = sources.objects.find((o) => o.uuid === id);
  const viewer = object && sources.viewerFor?.(object);
  if (viewer) return { kind: 'viewer', uuid: id, viewer };
  // A Memory has a `page.md` and opens in the page editor like a Note, even
  // though `page_list` excludes memories (spec `agent-memory`).
  if (object?.objectType === 'Memory') return { kind: 'page', uuid: id };
  const attachment = sources.objects.find((o) => o.uuid === id && o.objectType === 'Attachment');
  if (attachment) return { kind: 'attachment', uuid: id, title: attachment.title };
  if (sources.views.some((v) => v.uuid === id)) return { kind: 'view', uuid: id };
  return { kind: 'missing', uuid: id };
}
