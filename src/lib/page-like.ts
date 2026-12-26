/**
 * The objects that live in `page.md` and open in the page editor: Notes and
 * agent memories (spec `agent-memory`). `page_list` excludes memories, so
 * wikilinks by title read the vault's object list as well as its page list.
 */
import { currentType } from './object-types';

export interface PageLikeSource {
  uuid: string;
  title: string;
  objectType?: string;
}

/** Whether an object is a Memory, whose body is a `page.md`. */
export function isMemory(object: { objectType?: string }): boolean {
  return currentType(object.objectType ?? 'Note') === 'Memory';
}

/** Titles of Notes and Memories, for wikilink resolution. */
export function pageLikeTitles(
  pages: readonly { title: string }[],
  objects: readonly PageLikeSource[] = [],
): string[] {
  return [...pages.map((p) => p.title), ...objects.filter(isMemory).map((o) => o.title)];
}

/** UUID of the Note or Memory with `title`, Notes taking precedence. */
export function uuidOfPageLikeTitle(
  title: string,
  pages: readonly { uuid: string; title: string }[],
  objects: readonly PageLikeSource[] = [],
): string | undefined {
  return pages.find((p) => p.title === title)?.uuid ?? objects.find((o) => isMemory(o) && o.title === title)?.uuid;
}
