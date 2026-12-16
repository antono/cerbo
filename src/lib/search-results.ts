/**
 * What the search box finds: every object of the open vault by its title —
 * pages, databases, attachments, views and any other type — not pages only.
 * Pages come first, in the order the vault lists them, then the other objects
 * by title. An object that cannot be opened (`openable`) is left out.
 *
 * Pure: the search box passes the store's lists in, so vitest runs it.
 */

export interface SearchHit {
  uuid: string;
  title: string;
  /** The backend type: `Product` for a page, `Database`, `Attachment`, `View`, … */
  objectType: string;
}

export interface SearchSources {
  pages: readonly { uuid: string; title: string }[];
  objects: readonly { uuid: string; title: string; objectType: string }[];
  views: readonly { uuid: string; title: string; default?: boolean }[];
  /** Whether opening `uuid` does something (`openTarget` is not `missing`). */
  openable?: (uuid: string) => boolean;
}

/** At most this many hits are listed. */
export const SEARCH_LIMIT = 15;

/** Every object whose title contains `query` (case-insensitive); all of them for an empty query. */
export function searchHits(query: string, sources: SearchSources, limit = SEARCH_LIMIT): SearchHit[] {
  const q = query.toLowerCase().trim();
  const matches = (title: string) => !q || title.toLowerCase().includes(q);
  const seen = new Set<string>();
  const hits: SearchHit[] = [];

  for (const page of sources.pages) {
    if (seen.has(page.uuid)) continue;
    seen.add(page.uuid);
    if (matches(page.title)) hits.push({ uuid: page.uuid, title: page.title, objectType: 'Product' });
  }

  const others: SearchHit[] = [];
  const add = (hit: SearchHit) => {
    if (seen.has(hit.uuid)) return;
    seen.add(hit.uuid);
    if (!matches(hit.title)) return;
    if (sources.openable && !sources.openable(hit.uuid)) return;
    others.push(hit);
  };
  for (const o of sources.objects) add({ uuid: o.uuid, title: o.title, objectType: o.objectType });
  // "All notes" is not an object; the person's own views are.
  for (const v of sources.views) if (!v.default) add({ uuid: v.uuid, title: v.title, objectType: 'View' });
  others.sort((a, b) => a.title.localeCompare(b.title));

  return [...hits, ...others].slice(0, limit);
}
