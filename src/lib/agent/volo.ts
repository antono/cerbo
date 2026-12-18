/**
 * Settings of Volo, the agent built into Cerbo (spec `volo-agent`). The app
 * never receives the stored API key: only whether one is set.
 */
import { invoke } from '@tauri-apps/api/core';

export const VOLO_DEFAULT_BASE_URL = 'https://api.openai.com/v1';
export const OPENROUTER_BASE_URL = 'https://openrouter.ai/api/v1';
/** OpenRouter's router: picks a model per request; a start that needs no choice. */
export const OPENROUTER_DEFAULT_MODEL = 'openrouter/auto';
export const OPENROUTER_KEYS_URL = 'https://openrouter.ai/keys';

/** Where Volo's API is: OpenRouter (only the key is asked) or any other. */
export type VoloProvider = 'openrouter' | 'other';

/** Whether `baseUrl` is OpenRouter's. */
export function isOpenRouter(baseUrl: string): boolean {
  try {
    const host = new URL(baseUrl.trim()).hostname;
    return host === 'openrouter.ai' || host.endsWith('.openrouter.ai');
  } catch {
    return false;
  }
}

/** The provider the form opens with: OpenRouter unless another API is set up. */
export function initialProvider(settings: VoloSettingsView | null): VoloProvider {
  return settings?.configured && !isOpenRouter(settings.base_url) ? 'other' : 'openrouter';
}

/** The form for OpenRouter: its base URL, the stored model when Volo was there already. */
export function openRouterForm(settings: VoloSettingsView | null, apiKey: string, clearKey = false): VoloForm {
  const keepModel = settings?.configured && isOpenRouter(settings.base_url) && settings.model.trim() !== '';
  return {
    baseUrl: OPENROUTER_BASE_URL,
    model: keepModel ? settings.model : OPENROUTER_DEFAULT_MODEL,
    apiKey,
    clearKey,
  };
}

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

/** Why the form cannot be saved, or null. `hasKey`: a key is stored already. */
export function voloFormError(form: VoloForm, hasKey = false): string | null {
  const url = form.baseUrl.trim();
  if (isOpenRouter(url) && (form.clearKey || (form.apiKey.trim() === '' && !hasKey))) return 'Paste your OpenRouter API key';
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
