/**
 * Viewers: how an object that is not a Markdown page is shown in the editor
 * area. Each viewer is a plugin in its own folder, `viewers/<id>/viewer.ts`,
 * whose default export is a {@link ViewerPlugin}. Plugins are found at build
 * time, so adding a viewer is adding a folder: nothing else is registered by
 * hand. A plugin's component is loaded only when an object first needs it, so
 * a heavy viewer (PDF, say) costs nothing until used.
 *
 * Markdown pages are not plugins: they keep the page editor.
 */

import type { Component } from 'svelte';

/** The object a viewer shows, as the vault's object list gives it. */
export interface ViewedObject {
  uuid: string;
  title: string;
  /** `Database`, `Attachment`, … (the backend's object type). */
  objectType: string;
  /** Absolute path of an attachment's file; null when it has none here. */
  file?: string | null;
  /** An attachment whose bytes were never downloaded (LFS): it has no file. */
  notDownloaded?: boolean;
}

/** What a viewer's component receives. */
export interface ViewerProps {
  object: ViewedObject;
}

export interface ViewerPlugin {
  /** Unique id; by convention the plugin's folder name. */
  id: string;
  /** Human name, for menus and errors ("Database", "PDF"). */
  label: string;
  /** Whether this viewer can show `object`. */
  matches(object: ViewedObject): boolean;
  /** When several viewers match, the highest wins (default 0). */
  priority?: number;
  /** The viewer supports the app's view/edit mode toggle (default false). */
  editable?: boolean;
  /** Load the viewer's component (a dynamic `import()`). */
  load(): Promise<{ default: Component<ViewerProps> }>;
}

const discovered = import.meta.glob<{ default: ViewerPlugin }>('./*/viewer.ts', { eager: true });

/** The built-in viewers, found in `viewers/<id>/viewer.ts`. */
export const builtinViewers: readonly ViewerPlugin[] = Object.values(discovered).map((m) => m.default);

/** The viewer for `object`: the matching plugin of highest priority, or null. */
export function viewerFor(
  object: ViewedObject,
  plugins: readonly ViewerPlugin[] = builtinViewers,
): ViewerPlugin | null {
  let best: ViewerPlugin | null = null;
  for (const plugin of plugins) {
    if (!plugin.matches(object)) continue;
    if (!best || (plugin.priority ?? 0) > (best.priority ?? 0)) best = plugin;
  }
  return best;
}

/** The plugin with id `id`, or null. */
export function viewerById(id: string, plugins: readonly ViewerPlugin[] = builtinViewers): ViewerPlugin | null {
  return plugins.find((p) => p.id === id) ?? null;
}

/** The file extension of `path`, lowercase, without the dot ('' if none). */
export function extensionOf(path: string | null | undefined): string {
  const name = (path ?? '').split(/[\\/]/).pop() ?? '';
  const dot = name.lastIndexOf('.');
  return dot > 0 ? name.slice(dot + 1).toLowerCase() : '';
}

/**
 * The file extension of an attachment, from its file or, when its bytes are
 * not here, from its title (an attachment's title is its file name); '' for
 * any other object.
 */
export function attachmentExtension(object: ViewedObject): string {
  return object.objectType === 'Attachment' ? extensionOf(object.file ?? object.title) : '';
}

/** Why an attachment shows nothing: never downloaded, or no file at all. */
export function missingFileText(object: ViewedObject): string {
  return object.notDownloaded
    ? `${object.title} is not downloaded: its bytes are still on the LFS server; the next sync downloads it.`
    : `${object.title} has no file.`;
}
