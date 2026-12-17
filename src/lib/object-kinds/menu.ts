/**
 * Menu entries that create objects, built from the kinds registry so every
 * menu lists the same kinds in the same order (spec `object-creation`).
 */

import { ACTIONS, hotkeyText } from '../actions';
import { kindActionId, kinds, newKindLabel, type ObjectKind } from './registry.js';

/** A `RowMenu` entry. */
export interface NewMenuItem {
  /** `new:<kind id>`, the entry's `data-action` for tests. */
  id: string;
  label: string;
  icon: ObjectKind['icon'];
  /** The hotkey of the kind's command (`Ctrl+N` for a page). */
  hint?: string;
  onSelect: () => void;
}

/**
 * How entries are named: `kind` ("Page", in the toolbar's New menu), `new`
 * ("New page", the sidebar's Add menu) or `here` ("New page here", a folder's
 * row menu).
 */
export type NewMenuLabels = 'kind' | 'new' | 'here';

export function newMenuLabel(kind: ObjectKind, labels: NewMenuLabels): string {
  if (labels === 'kind') return kind.label;
  return labels === 'here' ? `${newKindLabel(kind)} here` : newKindLabel(kind);
}

/**
 * One entry per kind of `list`, creating it in folder `path` ('' is the
 * root). A failure goes to `onError`.
 */
export function newMenuItems(
  list: readonly ObjectKind[] = kinds(),
  { path = '', labels = 'kind', onError }: { path?: string; labels?: NewMenuLabels; onError: (message: string) => void },
): NewMenuItem[] {
  return list.map((kind) => {
    const hotkey = ACTIONS.find((a) => a.id === kindActionId(kind))?.hotkey;
    return {
      id: `new:${kind.id}`,
      label: newMenuLabel(kind, labels),
      icon: kind.icon,
      hint: hotkey ? hotkeyText(hotkey) : undefined,
      onSelect: () => {
        kind.create?.({ path }).catch((e) => onError(String(e)));
      },
    };
  });
}
