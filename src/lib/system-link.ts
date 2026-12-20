/**
 * A `cerbo:` link handed to Cerbo by another application (spec
 * `os-link-handler`): what it opens, or why it cannot.
 */
import { parseCerboUri } from './cerbo-uri';

export type SystemLink =
  /** Object `uuid` of vault `vault` (null: the open vault). */
  | { kind: 'object'; vault: string | null; uuid: string }
  | { kind: 'invalid'; message: string };

export function systemLink(href: string): SystemLink {
  const uri = parseCerboUri(href);
  if (uri?.kind === 'object' || uri?.kind === 'term') return { kind: 'object', vault: uri.vault, uuid: uri.uuid };
  return { kind: 'invalid', message: `Cerbo cannot open the link ${href.trim()}: it names no object of a vault.` };
}
