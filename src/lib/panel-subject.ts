/**
 * What the right panel is about: the object open in a viewer (a database),
 * else the page open in the editor. Each object kind names its own tabs
 * (`ObjectKind.rightPanels`); a page gets every tab, an object of no kind
 * (an attachment) the default set.
 *
 * Pure: the store passes its state in, so vitest runs it without a DOM.
 */

import { builtinKinds, kindById, kindForObjectType, type ObjectKind } from './object-kinds/registry.js';
import { ALL_RIGHT_PANELS, DEFAULT_OBJECT_PANELS, type RightPanelId } from './right-panels.js';

export interface PanelSubject {
  uuid: string;
  /** The object's kind id (`page`, `database`), or null for an object of no kind. */
  kind: string | null;
  /** Its title, for the agent's context chip. */
  title: string;
  /** The tabs it shows. */
  panels: readonly RightPanelId[];
}

export interface PanelSubjectInput {
  viewer: { uuid: string } | null;
  currentUuid: string | null;
  pages: readonly { uuid: string; title: string }[];
  objects: readonly { uuid: string; title: string; objectType: string }[];
}

function panelsFor(kind: ObjectKind | null): readonly RightPanelId[] {
  return kind?.rightPanels ?? DEFAULT_OBJECT_PANELS;
}

export function panelSubjectOf(
  input: PanelSubjectInput,
  kinds: readonly ObjectKind[] = builtinKinds,
): PanelSubject | null {
  if (input.viewer) {
    const uuid = input.viewer.uuid;
    const object = input.objects.find((o) => o.uuid === uuid) ?? null;
    const kind = kindForObjectType(object?.objectType, kinds);
    return { uuid, kind: kind?.id ?? null, title: object?.title ?? uuid, panels: panelsFor(kind) };
  }
  if (input.currentUuid) {
    const uuid = input.currentUuid;
    const page = kindById('page', kinds);
    const title = input.pages.find((p) => p.uuid === uuid)?.title ?? uuid;
    return { uuid, kind: 'page', title, panels: page?.rightPanels ?? ALL_RIGHT_PANELS };
  }
  return null;
}
