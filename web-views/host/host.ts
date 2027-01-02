/**
 * The way from a page to the application around it (`desktop/viewers/src/web`).
 * A page has nothing else: no network, no files, no daemon.
 */
interface Handler {
  postMessage(message: string): Promise<string>;
}

declare global {
  interface Window {
    webkit?: { messageHandlers?: { cerbo?: Handler } };
    /** What the application calls. */
    cerbo: { state(state: HostState): void; /** Save what waits; why something would be lost, or null. */ flush(): Promise<string | null> };
  }
}

/** What the page has to know of the application. Sent whole on every change. */
export interface HostState {
  /** The object to show; null while none is open. */
  object: { uuid: string; title: string; objectType: string } | null;
  vault: string | null;
  mode: 'write' | 'preview';
  narrow: boolean;
  dark: boolean;
  /** CSS colour of the desktop's accent, for fills and for text. */
  accent: string;
  accentText: string;
  prefixes: Record<string, string>;
  types: { type: string; label: string; plural: string; diffable: boolean }[];
  /** Grows when the text of an object may have changed. */
  revision: number;
  objects: {
    uuid: string;
    title: string;
    objectType: string;
    virtualPath: string | null;
    hasPage: boolean;
    file: string | null;
  }[];
}

/** Ask the application. Rejects with its error text. */
export async function call<T>(name: string, args: Record<string, unknown> = {}): Promise<T> {
  const handler = window.webkit?.messageHandlers?.cerbo;
  if (!handler) throw new Error('This page works only inside Cerbo');
  const answer = JSON.parse(await handler.postMessage(JSON.stringify({ name, args }))) as { ok?: T; error?: string };
  if (answer.error !== undefined) throw answer.error;
  return answer.ok as T;
}
