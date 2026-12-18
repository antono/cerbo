/**
 * Pages of a class for the page picker (spec `database-editing`, "Ref and page
 * cells"): which pages a `page` column with a `class` may offer, and which
 * stored links are not of that class.
 */
import { invoke } from '@tauri-apps/api/core';

/** The pages of one class, as `pages_of_class` answers. */
export interface ClassPagesInfo {
  /** The uuids of the pages of the class or a subclass; every page when `filtered` is false. */
  uuids: string[];
  /** The list is narrowed to the class; false when the index could not say (see `note`). */
  filtered: boolean;
  /** Why the picker lists all pages. */
  note?: string;
}

interface ClassPagesReply {
  pages: { uuid: string }[];
  filtered: boolean;
  note?: string;
}

/** Ask core for the pages of `cls`; a failure is an unfiltered list with the reason. */
export async function loadClassPages(cls: string): Promise<ClassPagesInfo> {
  try {
    const reply = await invoke<ClassPagesReply>('pages_of_class', { class: cls });
    return { uuids: reply.pages.map((p) => p.uuid), filtered: reply.filtered, note: reply.note };
  } catch (e) {
    return { uuids: [], filtered: false, note: String(e) };
  }
}

/** The classes the `page` columns of `columns` are narrowed to, each once. */
export function classesOf(columns: readonly { type: string; class?: string }[]): string[] {
  return [...new Set(columns.flatMap((c) => (c.type === 'page' && c.class ? [c.class] : [])))];
}
