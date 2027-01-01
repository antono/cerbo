/** In place of the web desktop's `stores.svelte`: the same names, filled by the application. */
import type { PrefixMap } from '#lib/mention-plugin';
import { setObjectTypes } from '#lib/object-types';
import { call, type HostState } from './host';

export const app = $state({
  object: null as HostState['object'],
  activeVaultId: null as string | null,
  editorTab: 'preview' as 'write' | 'preview',
  widthClass: 'wide' as 'wide' | 'narrow',
  prefixMap: null as PrefixMap | null,
  vaultObjects: [] as HostState['objects'],
  pages: [] as HostState['objects'],
});

const leaving = new Set<() => Promise<void> | void>();

export function onEditorLeave(hook: () => Promise<void> | void): () => void {
  leaving.add(hook);
  return () => leaving.delete(hook);
}

export function reportUnsaved(uuid: string, unsaved: boolean): void {
  call('unsaved', { uuid, unsaved }).catch(() => {});
}

export async function openCerboObject(uuid: string): Promise<void> {
  await call('open_object', { vault: null, uuid });
}

export async function openCerboObjectIn(vault: string | null, uuid: string): Promise<void> {
  await call('open_object', { vault, uuid });
}

let objects = '';

function show(state: HostState): void {
  setObjectTypes(state.types);
  app.activeVaultId = state.vault;
  app.editorTab = state.mode;
  app.widthClass = state.narrow ? 'narrow' : 'wide';
  app.prefixMap = state.prefixes as unknown as PrefixMap;
  // The cards read their objects again when these change.
  const now = JSON.stringify([state.revision, state.objects]);
  if (now !== objects) {
    objects = now;
    app.vaultObjects = state.objects;
    app.pages = state.objects.filter((o) => o.hasPage);
  }
  if (app.object?.uuid !== state.object?.uuid) app.object = state.object;
  const root = document.documentElement;
  root.classList.toggle('dark', state.dark);
  root.style.setProperty('--primary', state.accent);
  root.style.setProperty('--link', state.accentText);
}

/** Let the application in. Call once, when the page is ready to be shown. */
export function connect(): void {
  window.cerbo = {
    state: show,
    flush: async () => {
      const done = await Promise.allSettled([...leaving].map(async (hook) => hook()));
      const refused = done.find((d) => d.status === 'rejected');
      return refused ? String((refused.reason as Error)?.message ?? refused.reason) : null;
    },
  };
  void call('ready');
}
