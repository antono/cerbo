/**
 * Object kinds: what the person can create (spec `object-creation`, design
 * D3). Each kind is a plugin in its own folder, `object-kinds/<id>/kind.ts`,
 * whose default export is an {@link ObjectKind}. Kinds are found at build
 * time, so a new kind (a database, later) is a new folder. The toolbar's New
 * menu, the sidebar's Add menu, folder row menus and the command palette are
 * all built from {@link kinds}, so they list the same kinds in the same order.
 *
 * A kind's `create` loads the store when it runs, so importing the registry
 * (the action registry does) pulls in nothing else.
 */

import type { FilePlus } from 'lucide-svelte';
import type { RightPanelId } from '../right-panels.js';

export interface CreateOptions {
  /** Folder of the tree to create in; '' is the root. Ignored by kinds outside the tree. */
  path?: string;
}

export interface ObjectKind {
  /** Unique id; by convention the kind's folder name. */
  id: string;
  /** Singular name, capitalised: "Page", "View". */
  label: string;
  /** Any lucide icon; they all share one component type. */
  icon: typeof FilePlus;
  /** Place in every menu, lowest first. */
  order: number;
  /** The backend object type it makes (`Product`, `View`); none for a folder. */
  objectType?: string;
  /** Whether objects of this kind live in the folder tree (a view does not). */
  inTree: boolean;
  /**
   * Id of the palette action that creates it. Defaults to `object.new.<id>`;
   * page and folder keep their older ids (`page.new`, `folder.new`).
   */
  actionId?: string;
  /**
   * The right panel's tabs for an open object of this kind, any order (the
   * strip keeps its own). Absent: the default for objects
   * (`DEFAULT_OBJECT_PANELS`).
   */
  rightPanels?: readonly RightPanelId[];
  /**
   * Make one: at once, titled "Untitled <kind>", or by opening its dialog (a
   * folder). Absent for a kind made elsewhere (an ontology is imported or made
   * by an agent): it is then in no New menu and has no command.
   */
  create?(options?: CreateOptions): Promise<void>;
}

const discovered = import.meta.glob<{ default: ObjectKind }>('./*/kind.ts', { eager: true });

/** Kinds in menu order. */
export function sortKinds(list: readonly ObjectKind[]): ObjectKind[] {
  return [...list].sort((a, b) => a.order - b.order || a.id.localeCompare(b.id));
}

/** The built-in kinds, found in `object-kinds/<id>/kind.ts`, in menu order. */
export const builtinKinds: readonly ObjectKind[] = sortKinds(Object.values(discovered).map((m) => m.default));

/** Every kind that can be made here (it has `create`), in menu order. */
export function kinds(list: readonly ObjectKind[] = builtinKinds): readonly ObjectKind[] {
  return list.filter((k) => k.create);
}

/** The kinds that can be made inside a folder of the tree, in menu order. */
export function kindsInTree(list: readonly ObjectKind[] = builtinKinds): ObjectKind[] {
  return list.filter((k) => k.inTree && k.create);
}

/** The kind with id `id`, or null. */
export function kindById(id: string, list: readonly ObjectKind[] = builtinKinds): ObjectKind | null {
  return list.find((k) => k.id === id) ?? null;
}

/** The palette action id of `kind`. */
export function kindActionId(kind: ObjectKind): string {
  return kind.actionId ?? `object.new.${kind.id}`;
}

/** "New page", "New view": the label of a menu entry or command for `kind`. */
export function newKindLabel(kind: ObjectKind): string {
  return `New ${kind.label.toLowerCase()}`;
}

/** The kind that makes objects of backend type `objectType`, or null (an attachment). */
export function kindForObjectType(
  objectType: string | null | undefined,
  list: readonly ObjectKind[] = builtinKinds,
): ObjectKind | null {
  if (!objectType) return null;
  return list.find((k) => k.objectType === objectType) ?? null;
}
