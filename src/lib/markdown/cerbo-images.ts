/**
 * What the page preview and the editor's image widgets share about `cerbo:`
 * images and attachments (change `replace-carta-editor`, design D5): the
 * object list entry, the not-downloaded label and tooltip, the in-place
 * resolution of pending images, and the source of an `assets/` file. Nothing
 * here knows a rendering library.
 */
import { convertFileSrc } from '@tauri-apps/api/core';
import { objectUuidInVault } from '../cerbo-uri';

export interface VaultObject {
  uuid: string;
  title: string;
  objectType: string;
  /** Absolute path of an Attachment's file, from the backend (never built here). */
  file?: string | null;
  /** An Attachment whose bytes were never downloaded (LFS): no file, shown as not downloaded. */
  notDownloaded?: boolean;
}

/** The part of an `<img>` element [`resolvePendingImages`] touches. */
export interface PendingImage {
  getAttribute(name: string): string | null;
  setAttribute(name: string, value: string): void;
  removeAttribute(name: string): void;
  replaceWith?(node: unknown): void;
}

/**
 * Give the `cerbo:` images marked `data-cerbo-pending` in an already rendered
 * preview the file the object list now has for them, in place: no re-render,
 * so scroll and click handlers stay. Returns how many it resolved; images whose
 * object still has no file stay pending.
 */
export function resolvePendingImages(
  surface: { querySelectorAll(selector: string): Iterable<PendingImage> | ArrayLike<PendingImage> },
  objects: VaultObject[],
  makePlaceholder?: (label: string, alt: string, uuid: string) => unknown,
): number {
  let resolved = 0;
  for (const img of Array.from(surface.querySelectorAll('img[data-cerbo-pending]'))) {
    const uuid = img.getAttribute('data-cerbo-pending');
    const object = objects.find((o) => o.uuid === uuid);
    // The list now knows it, but its bytes were never downloaded: the
    // not-downloaded placeholder takes the image's place.
    if (uuid && object?.notDownloaded && makePlaceholder && img.replaceWith) {
      const alt = img.getAttribute('alt') ?? '';
      img.replaceWith(makePlaceholder(notDownloadedLabel(alt || object.title), alt, uuid));
      resolved += 1;
      continue;
    }
    const file = object?.file;
    if (!uuid || !file) continue;
    img.setAttribute('src', convertFileSrc(file));
    img.setAttribute('data-cerbo-uuid', uuid);
    img.removeAttribute('data-cerbo-pending');
    resolved += 1;
  }
  return resolved;
}

/** The text a not-downloaded attachment shows in place of its image. */
export function notDownloadedLabel(name: string): string {
  return `${name || 'Attachment'}: not downloaded`;
}

/** The tooltip of a not-downloaded attachment. */
export const NOT_DOWNLOADED_TITLE = 'Not downloaded: its bytes are still on the LFS server; the next sync downloads it';

/** The part of an element [`resolveDownloadedAttachments`] touches. */
export interface NotDownloadedElement {
  tagName: string;
  getAttribute(name: string): string | null;
  removeAttribute(name: string): void;
  classList: { remove(...tokens: string[]): void };
  replaceWith(node: unknown): void;
}

/**
 * Show the attachments marked `data-cerbo-not-downloaded` in an already
 * rendered preview whose bytes the object list now has (a sync downloaded
 * them), in place: a placeholder becomes its image, a link loses its mark.
 * `makeImage` builds the `<img>` (the document's, in the app). Returns how
 * many it resolved.
 */
export function resolveDownloadedAttachments(
  surface: { querySelectorAll(selector: string): Iterable<NotDownloadedElement> | ArrayLike<NotDownloadedElement> },
  objects: VaultObject[],
  makeImage: (src: string, alt: string, uuid: string) => unknown,
): number {
  let resolved = 0;
  for (const el of Array.from(surface.querySelectorAll('[data-cerbo-not-downloaded]'))) {
    const uuid = el.getAttribute('data-cerbo-not-downloaded');
    const object = objects.find((o) => o.uuid === uuid);
    if (!uuid || !object || object.notDownloaded || !object.file) continue;
    if (el.getAttribute('data-cerbo-image') === 'true') {
      el.replaceWith(makeImage(convertFileSrc(object.file), el.getAttribute('data-alt') ?? '', uuid));
    } else {
      el.removeAttribute('data-cerbo-not-downloaded');
      el.removeAttribute('title');
      el.classList.remove('cerbo-not-downloaded');
    }
    resolved += 1;
  }
  return resolved;
}

/** The decoded file name of an `assets/x` or `./assets/x` path, or null for any other. */
export function assetFilename(path: string): string | null {
  if (!path.startsWith('assets/') && !path.startsWith('./assets/')) return null;
  const clean = path.startsWith('./') ? path.slice(2) : path;
  const encoded = clean.replace('assets/', '');
  try {
    return decodeURIComponent(encoded);
  } catch {
    return encoded;
  }
}

/** The file URL of the asset `filename` of page `slug`, or null while the vault path or slug is unknown. */
export function assetSrc(vaultPath: string | null | undefined, slug: string | null | undefined, filename: string): string | null {
  if (!vaultPath || !slug) return null;
  const base = vaultPath.endsWith('/') ? vaultPath.slice(0, -1) : vaultPath;
  return convertFileSrc(`${base}/${slug}/assets/${filename}`);
}

/** The file URL of an object's file, for an `<img src>`. */
export function objectFileSrc(file: string): string {
  return convertFileSrc(file);
}

/** What [`resolveImageSource`] reads. */
export interface ImageLookups {
  vaultId?: string | null;
  objects: VaultObject[];
  vaultPath?: string | null;
  slug?: string | null;
}

/** What an image's `src` shows, for the preview and the editor's image widgets. */
export type ImageSource =
  /** Show this file. `uuid` is set for an Attachment object. */
  | { kind: 'image'; src: string; uuid?: string }
  /** An Attachment whose bytes were never downloaded: a placeholder. */
  | { kind: 'not-downloaded'; uuid: string; label: string }
  /** An object the list does not know yet, or knows without a file. */
  | { kind: 'pending'; uuid: string }
  /** Anything else (`https`, unresolved `assets/`): the `src` as written. */
  | { kind: 'plain' };

/** Resolve the `src` of `![alt](src)`: a `cerbo:` object, an `assets/` file, or neither. */
export function resolveImageSource(src: string, alt: string, look: ImageLookups): ImageSource {
  const uuid = objectUuidInVault(src, look.vaultId);
  if (uuid) {
    const object = look.objects.find((o) => o.uuid === uuid);
    // Its file holds only the LFS pointer: never shown as the image.
    if (object?.notDownloaded) return { kind: 'not-downloaded', uuid, label: notDownloadedLabel(alt || object.title) };
    if (object?.file) return { kind: 'image', src: objectFileSrc(object.file), uuid };
    return { kind: 'pending', uuid };
  }
  const filename = assetFilename(src);
  if (filename !== null) {
    const file = assetSrc(look.vaultPath, look.slug, filename);
    if (file) return { kind: 'image', src: file };
  }
  return { kind: 'plain' };
}
