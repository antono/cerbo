/**
 * What is open in the window, sent with each message so the agent knows where
 * the person is (change `agent-sees-open-object`): the object in the main area
 * (a page, or an object a viewer shows) and the view the sidebar shows. The
 * daemon tells the agent only when it changed.
 */
import type { ViewMeta } from '../view-tree';

/** An open object or view; mirrors `OpenRef` in `core/src/rpc/mod.rs`. */
export interface OpenRef {
  uuid: string;
  title: string;
  /** `Note` for a note, `Database`, `View`, ... */
  objectType: string;
  /** A temporary object (spec `temporary-objects`): not part of the vault. */
  temporary?: boolean;
}

/** Mirrors `OpenState` in `core/src/rpc/mod.rs`. */
export interface OpenState {
  object?: OpenRef;
  view?: OpenRef;
}

export interface OpenSources {
  /** The page in the editor; ignored while a viewer shows another object. */
  currentUuid: string | null;
  viewer: { uuid: string } | null;
  pages: readonly { uuid: string; title: string }[];
  objects: readonly { uuid: string; title: string; objectType: string }[];
  views: readonly ViewMeta[];
  /** The active view; null is the default view. */
  activeViewId: string | null;
  /** The open vault's temporary objects. */
  temporary?: readonly { uuid: string }[];
}

/** What is open, from the window's state. */
export function openState(s: OpenSources): OpenState {
  const open: OpenState = {};
  const uuid = s.viewer?.uuid ?? s.currentUuid;
  if (uuid) {
    const object = s.objects?.find((o) => o.uuid === uuid);
    const page = s.pages?.find((p) => p.uuid === uuid);
    const title = object?.title ?? page?.title;
    if (title !== undefined) open.object = { uuid, title, objectType: object?.objectType ?? 'Note' };
    if (open.object && s.temporary?.some((t) => t.uuid === uuid)) open.object.temporary = true;
  }
  const views = s.views ?? [];
  const view = s.activeViewId ? views.find((v) => v.uuid === s.activeViewId) : views.find((v) => v.default);
  if (view) open.view = { uuid: view.uuid, title: view.title, objectType: 'View' };
  return open;
}
