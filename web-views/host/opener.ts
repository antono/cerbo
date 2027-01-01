/** In place of `@tauri-apps/plugin-opener`. */
import { call } from './host';

export function openUrl(url: string | URL): Promise<void> {
  return call('open_url', { url: String(url) });
}
