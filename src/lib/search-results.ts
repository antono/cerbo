/**
 * What the search box finds in Objects mode: every object of the open vault
 * by its title — pages, databases, attachments, views and any other type —
 * not pages only (spec `object-search`). An object that cannot be opened
 * (`openable`) is left out.
 *
 * With text typed, hits are ordered by how well the title matches (whole
 * title, start of title, start of a word, anywhere), then by the search
 * history's rank, then pages before other objects, then by title. With
 * nothing typed, the search history comes first, then pages in the order the
 * vault lists them, then the other objects by title (change
 * `page-search-text-mode-and-history`, design D2).
 *
 * Pure: the search box passes the store's lists and the history in, so vitest
 * runs it.
 */

export interface SearchHit {
  uuid: string;
  title: string;
  /** The backend type: `Note` for a page, `Database`, `Attachment`, `View`, … */
  objectType: string;
}

export interface SearchSources {
  pages: readonly { uuid: string; title: string }[];
  objects: readonly { uuid: string; title: string; objectType: string }[];
  views: readonly { uuid: string; title: string; default?: boolean }[];
  /** Whether opening `uuid` does something (`openTarget` is not `missing`). */
  openable?: (uuid: string) => boolean;
  /**
   * The search history: uuid → rank, higher first (spec `search-history`).
   * The map's insertion order is the history's order.
   */
  history?: ReadonlyMap<string, number>;
}

/** At most this many hits are listed. */
export const SEARCH_LIMIT = 15;

/** Lower-cased, with `ё` read as `е`: how titles and queries are compared. */
export function foldText(text: string): string {
  return text.toLowerCase().replaceAll('ё', 'е');
}

/** A character that starts a new word after it. */
const WORD_BREAK = /[\s\p{P}\p{S}]/u;

/**
 * How well `title` matches `query` (both folded): 0 for the whole title, 1
 * for its start, 2 for the start of a word, 3 anywhere else, or `null` when
 * it does not contain the query at all.
 */
export function matchTier(title: string, query: string): number | null {
  if (!query) return 3;
  if (title === query) return 0;
  if (title.startsWith(query)) return 1;
  let from = 0;
  let found = false;
  for (;;) {
    const at = title.indexOf(query, from);
    if (at === -1) break;
    found = true;
    if (at > 0 && WORD_BREAK.test(title[at - 1])) return 2;
    from = at + 1;
  }
  return found ? 3 : null;
}

interface Candidate extends SearchHit {
  page: boolean;
  /** The page's place in the vault's list; other objects come after. */
  order: number;
}

/** Every openable object, once: pages first (as pages), then the rest. */
function candidates(sources: SearchSources): Candidate[] {
  const seen = new Set<string>();
  const list: Candidate[] = [];
  sources.pages.forEach((page, order) => {
    if (seen.has(page.uuid)) return;
    seen.add(page.uuid);
    list.push({ uuid: page.uuid, title: page.title, objectType: 'Note', page: true, order });
  });
  const add = (hit: SearchHit) => {
    if (seen.has(hit.uuid)) return;
    seen.add(hit.uuid);
    if (sources.openable && !sources.openable(hit.uuid)) return;
    list.push({ ...hit, page: false, order: Number.MAX_SAFE_INTEGER });
  };
  for (const o of sources.objects) add({ uuid: o.uuid, title: o.title, objectType: o.objectType });
  // "All notes" is not an object; the person's own views are.
  for (const v of sources.views) if (!v.default) add({ uuid: v.uuid, title: v.title, objectType: 'View' });
  return list;
}

const toHit = ({ uuid, title, objectType }: Candidate): SearchHit => ({ uuid, title, objectType });

/** Pages in vault order, then other objects by title. */
function byDefaultOrder(a: Candidate, b: Candidate): number {
  if (a.page !== b.page) return a.page ? -1 : 1;
  return a.page ? a.order - b.order : a.title.localeCompare(b.title);
}

/** The hits for `query`: see the module comment for the order. */
export function searchHits(query: string, sources: SearchSources, limit = SEARCH_LIMIT): SearchHit[] {
  const q = foldText(query.trim());
  const history = sources.history ?? new Map<string, number>();
  const all = candidates(sources);

  if (!q) {
    const byUuid = new Map(all.map((c) => [c.uuid, c]));
    const first: Candidate[] = [];
    for (const uuid of history.keys()) {
      const c = byUuid.get(uuid);
      if (c) first.push(c);
    }
    const listed = new Set(first.map((c) => c.uuid));
    const rest = all.filter((c) => !listed.has(c.uuid)).sort(byDefaultOrder);
    return [...first, ...rest].slice(0, limit).map(toHit);
  }

  const rank = (c: Candidate) => history.get(c.uuid) ?? 0;
  return all
    .map((c) => ({ c, tier: matchTier(foldText(c.title), q) }))
    .filter((x): x is { c: Candidate; tier: number } => x.tier !== null)
    .sort(
      (a, b) =>
        a.tier - b.tier ||
        rank(b.c) - rank(a.c) ||
        (a.c.page === b.c.page ? 0 : a.c.page ? -1 : 1) ||
        a.c.title.localeCompare(b.c.title),
    )
    .slice(0, limit)
    .map(({ c }) => toHit(c));
}
