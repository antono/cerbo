import { beforeEach, describe, expect, it, vi } from 'vitest';

// Spec `object-creation`: New view, Rename view, Delete view.
const VIEW = 'view-0137';
const DEFAULT = 'default-view-0137';
const calls: { cmd: string; args: unknown }[] = [];
let views: { uuid: string; title: string; default?: boolean }[] = [];

vi.mock('@tauri-apps/api/core', () => ({
  invoke: vi.fn(async (cmd: string, args?: Record<string, unknown>) => {
    calls.push({ cmd, args });
    switch (cmd) {
      case 'object_create':
        views.push({ uuid: VIEW, title: String(args?.title) });
        return VIEW;
      case 'view_list':
        return views;
      case 'object_rename':
        views = views.map((v) => (v.uuid === args?.uuid ? { ...v, title: String(args?.title) } : v));
        return undefined;
      case 'view_delete':
        views = views.filter((v) => v.uuid !== args?.uuid);
        return undefined;
      case 'view_get':
        return { uuid: VIEW, title: 'Untitled view', nodes: [] };
      case 'view_nodes':
        return [];
      default:
        return undefined;
    }
  }),
}));
vi.mock('@tauri-apps/plugin-dialog', () => ({ open: vi.fn() }));
vi.mock('@tauri-apps/api/path', () => ({ homeDir: vi.fn() }));
vi.mock('@tauri-apps/api/window', () => ({ getCurrentWindow: () => ({ destroy: vi.fn() }) }));

const { app, newView, renameView, deleteView, triggerRenameView, triggerDeleteView, customActiveView, NEW_VIEW_TITLE } =
  await import('./stores.svelte');

describe('views made and changed from the app', () => {
  beforeEach(() => {
    calls.length = 0;
    views = [{ uuid: DEFAULT, title: 'All notes', default: true }];
    app.activeVaultId = 'vault-137';
    app.activeViewId = null;
    app.views = [...views];
    app.renameViewUuid = null;
    app.confirmDeleteViewUuid = null;
  });

  it('makes an empty "Untitled view", shows it and asks for its name', async () => {
    const uuid = await newView();
    expect(uuid).toBe(VIEW);
    expect(calls[0]).toEqual({ cmd: 'object_create', args: { objectType: 'View', title: NEW_VIEW_TITLE, virtualPath: null } });
    expect(NEW_VIEW_TITLE).toBe('Untitled view');
    expect(app.activeViewId).toBe(VIEW);
    expect(app.renameViewUuid).toBe(VIEW);
  });

  it('renames a view and lists the new title', async () => {
    await newView();
    await renameView(VIEW, 'Reading');
    expect(app.views.find((v) => v.uuid === VIEW)?.title).toBe('Reading');
  });

  it('deletes the shown view and goes back to "All notes"', async () => {
    await newView();
    await deleteView(VIEW);
    expect(calls.some((c) => c.cmd === 'view_delete')).toBe(true);
    expect(app.activeViewId).toBeNull();
    expect(app.views.map((v) => v.uuid)).toEqual([DEFAULT]);
  });

  it('offers neither rename nor delete for "All notes"', () => {
    expect(customActiveView()).toBeNull();
    triggerRenameView();
    triggerDeleteView();
    expect(app.renameViewUuid).toBeNull();
    expect(app.confirmDeleteViewUuid).toBeNull();
  });

  it('asks before deleting a view of the person\'s own', async () => {
    await newView();
    app.renameViewUuid = null;
    triggerDeleteView();
    expect(app.confirmDeleteViewUuid).toBe(VIEW);
    expect(calls.some((c) => c.cmd === 'view_delete')).toBe(false);
  });
});
