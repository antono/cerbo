/**
 * The row menu of a page or object row in the "All notes" tree (spec
 * `object-tree`, "Object row actions"). Pure, so the entries are tested
 * without the component.
 */
import { FileText, FolderInput, Pencil, Trash2, type FilePlus } from 'lucide-svelte';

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
}

/**
 * Open, Move to…, Rename, the row's order entries, "Add to view" entries
 * (pages only: views hold pages) and Delete last.
 */
export function objectRowMenu(
  row: { noPage?: boolean },
  actions: RowActions,
  order: TreeMenuItem[] = [],
  addToView: TreeMenuItem[] = [],
): TreeMenuItem[] {
  return [
    { id: 'row.open', label: 'Open', icon: FileText, onSelect: actions.open },
    { id: 'row.move', label: 'Move to…', icon: FolderInput, onSelect: actions.move },
    { id: 'row.rename', label: 'Rename', icon: Pencil, onSelect: actions.rename },
    ...order,
    ...(row.noPage ? [] : addToView),
    { id: 'row.delete', label: 'Delete', icon: Trash2, danger: true, onSelect: actions.remove },
  ];
}
