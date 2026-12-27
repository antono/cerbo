/**
 * The row menu of a page or object row in the "All notes" tree (spec
 * `object-tree`, "Object row actions"). Pure, so the entries are tested
 * without the component.
 */
import { FileText, FolderInput, Link, MessageSquarePlus, Pencil, Trash2, type FilePlus } from 'lucide-svelte';

export interface TreeMenuItem {
  id?: string;
  label: string;
  icon?: typeof FilePlus;
  danger?: boolean;
  disabled?: boolean;
  onSelect: () => void;
}

export interface RowActions {
  open(): void;
  move(): void;
  rename(): void;
  remove(): void;
  /** Copy a Markdown link to the object; absent where the row cannot link an object. */
  copyLink?: () => void;
  /** Add the object to the agent composer's context; absent where there is no Agent panel. */
  addToChat?: () => void;
}

/**
 * Open, Add to chat context (where there is an Agent panel), Move to…,
 * Rename, Copy link (where an object can be linked), the row's order entries,
 * "Add to view" entries (for every object) and Delete last.
 */
export function objectRowMenu(
  _row: { noPage?: boolean } = {},
  actions: RowActions,
  order: TreeMenuItem[] = [],
  addToView: TreeMenuItem[] = [],
): TreeMenuItem[] {
  return [
    { id: 'row.open', label: 'Open', icon: FileText, onSelect: actions.open },
    ...(actions.addToChat ? [addToChatItem(actions.addToChat)] : []),
    { id: 'row.move', label: 'Move to…', icon: FolderInput, onSelect: actions.move },
    { id: 'row.rename', label: 'Rename', icon: Pencil, onSelect: actions.rename },
    ...(actions.copyLink ? [{ id: 'row.copy-link', label: 'Copy link', icon: Link, onSelect: actions.copyLink }] : []),
    ...order,
    ...addToView,
    { id: 'row.delete', label: 'Delete', icon: Trash2, danger: true, onSelect: actions.remove },
  ];
}

/** The "Add to chat context" entry of an object row. */
export function addToChatItem(onSelect: () => void): TreeMenuItem {
  return { id: 'row.add-to-chat', label: 'Add to chat context', icon: MessageSquarePlus, onSelect };
}
