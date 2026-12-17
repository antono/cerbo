/**
 * Settings of Volo, the agent built into Cerbo (spec `volo-agent`). The app
 * never receives the stored API key: only whether one is set.
 */
import { invoke } from '@tauri-apps/api/core';

export const VOLO_DEFAULT_BASE_URL = 'https://api.openai.com/v1';

/** What `volo_settings_get` / `volo_settings_set` answer. */
export interface VoloSettingsView {
  base_url: string;
  model: string;
  has_key: boolean;
  /** Whether Volo is set up (its settings file exists). */
  configured: boolean;
}

export interface VoloForm {
  baseUrl: string;
  model: string;
  /** Empty: keep the stored key. */
  apiKey: string;
  /** Remove the stored key (a local server needs none). */
  clearKey: boolean;
}

/** Why the form cannot be saved, or null. */
export function voloFormError(form: VoloForm): string | null {
  const url = form.baseUrl.trim();
  if (!/^https?:\/\/\S+$/.test(url)) return 'The base URL must start with https:// or http://';
  if (form.model.trim() === '') return 'Enter the model name';
  return null;
}

/** The arguments of `volo_settings_set`. */
export function voloSaveArgs(form: VoloForm): { baseUrl: string; model: string; apiKey: string | null; clearKey: boolean } {
  const key = form.apiKey.trim();
  return {
    baseUrl: form.baseUrl.trim(),
    model: form.model.trim(),
    apiKey: form.clearKey || key === '' ? null : key,
    clearKey: form.clearKey,
  };
}

/** The placeholder of the key field: say what an empty field does. */
export function keyPlaceholder(settings: VoloSettingsView | null): string {
  return settings?.has_key ? 'Stored: leave empty to keep it' : 'sk-…  (empty for a local server)';
}

export async function loadVoloSettings(): Promise<VoloSettingsView> {
  return invoke<VoloSettingsView>('volo_settings_get');
}

export async function saveVoloSettings(form: VoloForm): Promise<VoloSettingsView> {
  return invoke<VoloSettingsView>('volo_settings_set', voloSaveArgs(form));
}
