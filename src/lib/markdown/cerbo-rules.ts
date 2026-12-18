/**
 * The Cerbo syntax of the markdown-it renderer (change `replace-carta-editor`,
 * design D5), ported from the mdast and rehype transformers of
 * `wikilink-plugin.ts` and `mention-plugin.ts`:
 *
 * - `[[Title]]` wikilinks, resolved or broken; `![[file]]` asset embeds;
 * - `cerbo:` links (own vault, foreign vault, not downloaded) and `assets/` links;
 * - `cerbo:` and `assets/` images (resolved, pending, not downloaded);
 * - `[text]{prefix:Type}` mentions.
 *
 * Lookups (`getPages`, `getVaultObjects` ...) are read at render time, at
 * most once per render, so one renderer serves a page whose lists change.
 */
import type { MarkdownIt, StateInline } from 'markdown-it';
import { isForeignObjectUri, objectUuidInVault } from '../cerbo-uri';
import { resolveMentionType, type PrefixMap } from '../mention-plugin';
import {
  assetFilename,
  assetSrc,
  NOT_DOWNLOADED_TITLE,
  notDownloadedLabel,
  objectFileSrc,
  type VaultObject,
} from './cerbo-images';

export interface CerboContext {
  /** Titles of the vault's pages: a wikilink to one of them is resolved. */
  getPages: () => string[];
  /** Vault objects with their files, for `cerbo:` links and images. */
  getVaultObjects: () => VaultObject[];
  /** The vault root, for the file URL of `assets/` images. */
  getVaultPath: () => string | null | undefined;
  /** The current page's slug, for the file URL of `assets/` images. */
  getSlug: () => string | null | undefined;
  /** The open vault's id: `cerbo://<id>/<uuid>` names an object of this vault. */
  getVaultId?: () => string | null | undefined;
  /** The vault's prefix map for mentions, or null before it loads. */
  getPrefixes?: () => PrefixMap | null;
  /**
   * Called while rendering for a `cerbo:` image whose object the list does
   * not know yet (or knows without a file): the image keeps its `cerbo:` src
   * and is marked `data-cerbo-pending`.
   */
  onUnknownObject?: (uuid: string) => void;
}

/** Derive a slug from a page title (mirrors Rust derive_slug logic). */
export function titleToSlug(title: string): string {
  return title
    .toLowerCase()
    .normalize('NFKD')
    .replace(/[̀-ͯ]/g, '') // strip diacritics
    .replace(/[^a-z0-9\s-]/g, '')
    .trim()
    .replace(/[\s_]+/g, '-')
    .replace(/-+/g, '-')
    .replace(/^-+|-+$/g, '');
}

const IMAGE_FILE = /\.(png|jpe?g|gif|svg|webp)$/i;

// Only an identifier-shaped prefix counts, so task lists, links and other
// bracket syntax next to a mention stay untouched.
const MENTION = /\[([^\[\]\n]+)\]\{([A-Za-z_][\w.-]*):([^\s{}\[\]]+)\}/y;

/** What one render reads from the context, looked up lazily and once. */
class Lookups {
  private pagesList?: string[];
  private objectsList?: VaultObject[];
  private prefixes?: PrefixMap | null;
  readonly vaultId: string | null;
  readonly vaultPath: string | null | undefined;
  readonly slug: string | null | undefined;

  constructor(private readonly ctx: CerboContext) {
    this.vaultId = ctx.getVaultId?.() ?? null;
    this.vaultPath = ctx.getVaultPath();
    this.slug = ctx.getSlug();
  }
  get pages(): string[] {
    return (this.pagesList ??= this.ctx.getPages());
  }
  get objects(): VaultObject[] {
    return (this.objectsList ??= this.ctx.getVaultObjects());
  }
  get mentionPrefixes(): PrefixMap | null {
    if (this.prefixes === undefined) this.prefixes = this.ctx.getPrefixes?.() ?? null;
    return this.prefixes;
  }
  unknownObject(uuid: string): void {
    this.ctx.onUnknownObject?.(uuid);
  }
}

type Env = { cerbo?: Lookups };

export function cerboRules(md: MarkdownIt, ctx: CerboContext): void {
  const escape = md.utils.escapeHtml;
  const lookups = (env: unknown): Lookups => ((env as Env).cerbo ??= new Lookups(ctx));

  // ── Inline syntax ──────────────────────────────────────────────────────────

  /** `[[Title]]` and `![[file]]`. */
  md.inline.ruler.before('link', 'cerbo_wikilink', (state: StateInline, silent: boolean) => {
    const src = state.src;
    let pos = state.pos;
    const isEmbed = src.charCodeAt(pos) === 0x21; /* ! */
    if (isEmbed) pos++;
    if (src.charCodeAt(pos) !== 0x5b || src.charCodeAt(pos + 1) !== 0x5b) return false;
    const end = src.indexOf(']]', pos + 2);
    if (end < 0 || end >= state.posMax) return false;
    const title = src.slice(pos + 2, end);
    if (!title || title.includes(']')) return false;
    if (!silent) {
      const token = state.push('cerbo_wikilink', '', 0);
      token.content = title;
      token.meta = { embed: isEmbed };
    }
    state.pos = end + 2;
    return true;
  });

  /** `[text]{prefix:Type}`, taken before a link reference can claim `[text]`. */
  md.inline.ruler.before('link', 'cerbo_mention', (state: StateInline, silent: boolean) => {
    if (state.src.charCodeAt(state.pos) !== 0x5b) return false;
    MENTION.lastIndex = state.pos;
    const match = MENTION.exec(state.src);
    if (!match || state.pos + match[0].length > state.posMax) return false;
    if (!silent) {
      const token = state.push('cerbo_mention', '', 0);
      token.content = match[1];
      token.meta = { prefix: match[2], local: match[3] };
    }
    state.pos += match[0].length;
    return true;
  });

  // ── Output ─────────────────────────────────────────────────────────────────

  md.renderer.rules.cerbo_wikilink = (tokens, idx, _options, env) => {
    const token = tokens[idx];
    const title = token.content;
    const e = escape(title);
    if ((token.meta as { embed: boolean }).embed) {
      // `![[x.png]]` is an image of the page's assets, anything else a file link.
      if (IMAGE_FILE.test(title)) {
        const src = assetSrc(lookups(env).vaultPath, lookups(env).slug, title) ?? `assets/${title}`;
        return `<img src="${escape(src)}" alt="${e}" data-wikilink-asset="true">`;
      }
      return `<a class="asset-link" data-asset="true" data-asset-filename="${e}" href="#">📎 ${e}</a>`;
    }
    const resolved = lookups(env).pages.includes(title);
    return (
      `<a class="wikilink ${resolved ? 'wikilink-resolved' : 'wikilink-broken'}" data-wikilink="true" ` +
      `data-wikilink-title="${e}" data-wikilink-slug="${escape(titleToSlug(title))}" ` +
      `data-wikilink-resolved="${resolved}" href="#">${e}</a>`
    );
  };

  md.renderer.rules.cerbo_mention = (tokens, idx, _options, env) => {
    const { prefix, local } = tokens[idx].meta as { prefix: string; local: string };
    const type = resolveMentionType(lookups(env).mentionPrefixes, prefix, local);
    let attrs = `data-mention-type="${escape(type.written)}"`;
    let title = type.written;
    let cls = 'mention';
    if (type.status === 'resolved') {
      attrs += ` data-mention-iri="${escape(type.iri)}"`;
      title = `${type.written}\n${type.iri}`;
    } else if (type.status === 'unresolved') {
      cls = 'mention unresolved';
      title = `${type.written}\nUnknown prefix "${type.prefix}" in this vault`;
    }
    return `<span class="${cls}" ${attrs} title="${escape(title)}">${escape(tokens[idx].content)}</span>`;
  };

  /** Links to vault objects and assets: marks and rewritten attributes on the `a`. */
  const defaultLinkOpen =
    md.renderer.rules.link_open ?? ((tokens, idx, options, _env, self) => self.renderToken(tokens, idx, options));
  md.renderer.rules.link_open = (tokens, idx, options, env, self) => {
    const token = tokens[idx];
    const href = String(token.attrGet('href') ?? '');
    if (href.startsWith('cerbo:')) {
      const vaultId = lookups(env).vaultId;
      const uuid = objectUuidInVault(href, vaultId);
      if (uuid) {
        token.attrSet('class', 'cerbo-link');
        token.attrSet('data-cerbo-link', 'true');
        token.attrSet('data-cerbo-uuid', uuid);
        // A link to an attachment whose bytes were never downloaded says so
        // (spec `vault-git-lfs`).
        if (lookups(env).objects.find((o) => o.uuid === uuid)?.notDownloaded) {
          token.attrSet('class', 'cerbo-link cerbo-not-downloaded');
          token.attrSet('data-cerbo-not-downloaded', uuid);
          token.attrSet('title', NOT_DOWNLOADED_TITLE);
        }
      } else if (isForeignObjectUri(href, vaultId)) {
        // Stays a link, marked foreign; the href is kept as written.
        token.attrSet('class', 'cerbo-link cerbo-link-foreign');
        token.attrSet('data-cerbo-foreign', 'true');
      }
    }
    const filename = assetFilename(href);
    if (filename !== null) {
      token.attrSet('data-asset', 'true');
      token.attrSet('data-asset-filename', filename);
      token.attrSet('href', '#');
    }
    return defaultLinkOpen(tokens, idx, options, env, self);
  };

  /** Images: `cerbo:` objects (file, pending, not downloaded) and `assets/` files. */
  md.renderer.rules.image = (tokens, idx, options, env, self) => {
    const token = tokens[idx];
    const alt = self.renderInlineAsText(token.children ?? [], options, env);
    const src = String(token.attrGet('src') ?? '');
    const look = lookups(env);
    const uuid = objectUuidInVault(src, look.vaultId);
    if (uuid) {
      // `![name](cerbo:///<uuid>)`: an Attachment's file at the path the
      // backend lists for it; the vault layout lives in the backend only.
      const object = look.objects.find((o) => o.uuid === uuid);
      if (object?.notDownloaded) {
        // Its file holds only the LFS pointer: never shown as the image.
        return (
          `<span class="cerbo-not-downloaded" data-cerbo-not-downloaded="${escape(uuid)}" data-cerbo-image="true" ` +
          `data-alt="${escape(alt)}" title="${escape(NOT_DOWNLOADED_TITLE)}">${escape(notDownloadedLabel(alt || object.title))}</span>`
        );
      }
      if (object?.file) {
        token.attrSet('src', objectFileSrc(object.file));
        token.attrSet('data-cerbo-uuid', uuid);
      } else {
        token.attrSet('data-cerbo-pending', uuid);
        look.unknownObject(uuid);
      }
    }
    const filename = assetFilename(src);
    if (filename !== null) {
      const file = assetSrc(look.vaultPath, look.slug, filename);
      if (file) token.attrSet('src', file);
    }
    token.attrSet('alt', alt);
    return self.renderToken(tokens, idx, options);
  };
}
