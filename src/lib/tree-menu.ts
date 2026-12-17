/**
 * The row menu of a page or object row in the "All notes" tree (spec
 * `object-tree`, "Object row actions"). Pure, so the entries are tested
 * without the component.
 */
import { FileText, FolderInput, MessageSquarePlus, Pencil, Trash2, type FilePlus } from 'lucide-svelte';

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
  /** Add the object to the agent composer's context; absent where there is no Agent panel. */
  addToChat?: () => void;
}

/**
 * Open, Add to chat context (where there is an Agent panel), Move to…,
 * Rename, the row's order entries, "Add to view" entries (pages only: views
 * hold pages) and Delete last.
 */
export function objectRowMenu(
  row: { noPage?: boolean },
  actions: RowActions,
  order: TreeMenuItem[] = [],
  addToView: TreeMenuItem[] = [],
): TreeMenuItem[] {
  return [
    { id: 'row.open', label: 'Open', icon: FileText, onSelect: actions.open },
    ...(actions.addToChat ? [addToChatItem(actions.addToChat)] : []),
    { id: 'row.move', label: 'Move to…', icon: FolderInput, onSelect: actions.move },
    { id: 'row.rename', label: 'Rename', icon: Pencil, onSelect: actions.rename },
    ...order,
    ...(row.noPage ? [] : addToView),
    { id: 'row.delete', label: 'Delete', icon: Trash2, danger: true, onSelect: actions.remove },
  ];
}

/** The "Add to chat context" entry of an object row. */
export function addToChatItem(onSelect: () => void): TreeMenuItem {
  return { id: 'row.add-to-chat', label: 'Add to chat context', icon: MessageSquarePlus, onSelect };
}
