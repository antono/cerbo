/** In place of `@tauri-apps/api/core`. */
import { call } from './host';

export function invoke<T>(name: string, args?: Record<string, unknown>): Promise<T> {
  return call<T>(name, args);
}

/** A picture of the vault: the application serves it, and only from the open vault. */
export function convertFileSrc(path: string): string {
  return `cerbo-page://file/${encodeURIComponent(path)}`;
}
