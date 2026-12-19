/**
 * Mention types (HackMD annotations): `[Berlin]{schema:Place}` shows the type
 * as written and as a full IRI (design D3). The syntax itself is parsed by the
 * renderer (`markdown/cerbo-rules.ts`) and the editor; this file resolves a
 * written `prefix:Local` against the vault's prefix map.
 */

// ── Resolution ────────────────────────────────────────────────────────────────

/** `prefix → namespace`, as returned by `prefix_map_get`. */
export type PrefixMap = Record<string, string>;

export type MentionType =
  | { status: 'resolved'; written: string; iri: string }
  | { status: 'unresolved'; written: string; prefix: string }
  // The vault's prefix map has not loaded (or failed to): no warning then.
  | { status: 'unknown'; written: string };

export function resolveMentionType(
  prefixes: PrefixMap | null,
  prefix: string,
  local: string,
): MentionType {
  const written = `${prefix}:${local}`;
  if (!prefixes) return { status: 'unknown', written };
  const namespace = Object.prototype.hasOwnProperty.call(prefixes, prefix) ? prefixes[prefix] : undefined;
  if (namespace === undefined) return { status: 'unresolved', written, prefix };
  return { status: 'resolved', written, iri: namespace + local };
}
