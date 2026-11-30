/**
 * The one frontend parser and printer for `cerbo:` URIs (change
 * `unify-cerbo-uris`, design D2 and D5). Mirrors `CerboUri` in
 * `core/src/uri.rs`.
 *
 * ```
 * cerbo:///<object>                 object of the current vault (page.md form)
 * cerbo://<vault>/<object>          object, absolute (graph, SPARQL, API)
 * cerbo://<vault>/<object>#Term     vault-owned vocabulary term (not a link)
 * cerbo:///<object>#Term            the same term, as written in vault files
 * cerbo://system/<path>             Cerbo's own namespaces, never page links
 * ```
 *
 * The old forms `cerbo://<uuid>` and `cerbo://objects/<uuid>` are not read:
 * they parse to null. So does anything else that fits none of the forms
 * above, such as `cerbo://<vault>/graphs/similarity`, a trailing slash, a
 * query string, or an authority that is neither a UUID, `system` nor empty.
 * UUIDs are returned in lower case.
 */

const UUID = '[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}';

/** `cerbo://` + (vault UUID or empty) + `/` + object UUID + optional `#term`. */
const OBJECT = new RegExp(`^cerbo://(${UUID})?/(${UUID})(?:#([^#\\s]+))?$`);
/** `cerbo://system/` + a non-empty path. */
const SYSTEM = /^cerbo:\/\/system\/(\S+)$/;

export type CerboUri =
  /** An object; `vault` is null for the empty authority (the current vault). */
  | { kind: 'object'; vault: string | null; uuid: string }
  /** A vocabulary term of an object (`…#Term`); not a page link. */
  | { kind: 'term'; vault: string | null; uuid: string; term: string }
  /** `cerbo://system/<path>`; `path` is everything after `system/`. */
  | { kind: 'system'; path: string };

/** The parts of a `cerbo:` URI, or null when it is not one of the valid forms. */
export function parseCerboUri(s: string): CerboUri | null {
  const text = s.trim();
  const object = OBJECT.exec(text);
  if (object) {
    const vault = object[1] ? object[1].toLowerCase() : null;
    const uuid = object[2].toLowerCase();
    if (object[3] !== undefined) return { kind: 'term', vault, uuid, term: object[3] };
    return { kind: 'object', vault, uuid };
  }
  const system = SYSTEM.exec(text);
  if (system) return { kind: 'system', path: system[1] };
  return null;
}

/** `cerbo:///<uuid>`: the form written into a vault's own files. */
export function localObjectUri(uuid: string): string {
  return `cerbo:///${uuid.toLowerCase()}`;
}

/** `cerbo://<vault>/<uuid>`: the absolute IRI of an object. */
export function absoluteObjectUri(vaultId: string, uuid: string): string {
  return `cerbo://${vaultId.toLowerCase()}/${uuid.toLowerCase()}`;
}

/**
 * The object UUID if `s` names an object of the current vault: the relative
 * form, or the absolute form whose vault is `currentVaultId`. Null for other
 * vaults, terms, system URIs, old forms and anything invalid. With no current
 * vault known only the relative form counts.
 */
export function objectUuidInVault(s: string, currentVaultId: string | null | undefined): string | null {
  const uri = parseCerboUri(s);
  if (uri?.kind !== 'object') return null;
  if (uri.vault === null) return uri.uuid;
  return currentVaultId && uri.vault === currentVaultId.toLowerCase() ? uri.uuid : null;
}

/** True if `s` names an object of a vault other than `currentVaultId`. */
export function isForeignObjectUri(s: string, currentVaultId: string | null | undefined): boolean {
  const uri = parseCerboUri(s);
  if (uri?.kind !== 'object' || uri.vault === null) return false;
  return !currentVaultId || uri.vault !== currentVaultId.toLowerCase();
}
