/**
 * What opening a Cerbo object means, by what kind of object it is. Shared by
 * links in pages and links in the agent's replies, so both open a page, an
 * attachment or a view the same way.
 */

export type OpenTarget =
  /** An object with a `page.md` (a page, an imported source, an ontology). */
  | { kind: 'page'; uuid: string }
  /** A binary file: opened in the system's default application. */
  | { kind: 'attachment'; uuid: string; title: string }
  /** An alternative sidebar tree: shown in the sidebar. */
  | { kind: 'view'; uuid: string }
  /** Nothing of this vault has that UUID. */
  | { kind: 'missing'; uuid: string };

export interface OpenSources {
  pages: readonly { uuid: string }[];
  objects: readonly { uuid: string; title: string; objectType: string }[];
  views: readonly { uuid: string }[];
}

/** Decide how to open object `uuid` of the open vault. */
export function openTarget(uuid: string, sources: OpenSources): OpenTarget {
  const id = uuid.toLowerCase();
  if (sources.pages.some((p) => p.uuid === id)) return { kind: 'page', uuid: id };
  const attachment = sources.objects.find((o) => o.uuid === id && o.objectType === 'Attachment');
  if (attachment) return { kind: 'attachment', uuid: id, title: attachment.title };
  if (sources.views.some((v) => v.uuid === id)) return { kind: 'view', uuid: id };
  return { kind: 'missing', uuid: id };
}
