/**
 * Settings of Agilo, the agent built into Cerbo (spec `agilo-agent`). The app
 * never receives the stored API key: only whether one is set.
 */
import { invoke } from '@tauri-apps/api/core';

export const AGILO_DEFAULT_BASE_URL = 'https://api.openai.com/v1';
export const OPENROUTER_BASE_URL = 'https://openrouter.ai/api/v1';
/** OpenRouter's router: picks a model per request; a start that needs no choice. */
export const OPENROUTER_DEFAULT_MODEL = 'openrouter/auto';
export const OPENROUTER_KEYS_URL = 'https://openrouter.ai/keys';

/** Where Agilo's API is: OpenRouter (only the key is asked) or any other. */
export type AgiloProvider = 'openrouter' | 'other';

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
export function initialProvider(settings: AgiloSettingsView | null): AgiloProvider {
  return settings?.configured && !isOpenRouter(settings.base_url) ? 'other' : 'openrouter';
}

/** The form for OpenRouter: its base URL, the stored model when Agilo was there already. */
export function openRouterForm(settings: AgiloSettingsView | null, apiKey: string, clearKey = false): AgiloForm {
  const keepModel = settings?.configured && isOpenRouter(settings.base_url) && settings.model.trim() !== '';
  return {
    baseUrl: OPENROUTER_BASE_URL,
    model: keepModel ? settings.model : OPENROUTER_DEFAULT_MODEL,
    apiKey,
    clearKey,
  };
}

/** What `agilo_settings_get` / `agilo_settings_set` answer. */
export interface AgiloSettingsView {
  base_url: string;
  model: string;
  has_key: boolean;
  /** The stored key masked for display (`sk-or-v1-…a7fd`); the key itself never reaches the app. */
  key_hint?: string | null;
  /** Whether Agilo is set up (its settings file exists). */
  configured: boolean;
}

export interface AgiloForm {
  baseUrl: string;
  model: string;
  /** Empty: keep the stored key. */
  apiKey: string;
  /** Remove the stored key (a local server needs none). */
  clearKey: boolean;
}

/** Why the form cannot be saved, or null. `hasKey`: a key is stored already. */
export function agiloFormError(form: AgiloForm, hasKey = false): string | null {
  const url = form.baseUrl.trim();
  if (isOpenRouter(url) && (form.clearKey || (form.apiKey.trim() === '' && !hasKey))) return 'Paste your OpenRouter API key';
  if (!/^https?:\/\/\S+$/.test(url)) return 'The base URL must start with https:// or http://';
  if (form.model.trim() === '') return 'Enter the model name';
  return null;
}

/** The arguments of `agilo_settings_set`. */
export function agiloSaveArgs(form: AgiloForm): { baseUrl: string; model: string; apiKey: string | null; clearKey: boolean } {
  const key = form.apiKey.trim();
  return {
    baseUrl: form.baseUrl.trim(),
    model: form.model.trim(),
    apiKey: form.clearKey || key === '' ? null : key,
    clearKey: form.clearKey,
  };
}

/** Whether the stored key belongs to `provider`: a key for another API is not an OpenRouter key. */
export function storedKeyFits(settings: AgiloSettingsView | null, provider: AgiloProvider): boolean {
  return settings?.has_key === true && isOpenRouter(settings.base_url) === (provider === 'openrouter');
}

/** Shortest text taken for a whole OpenRouter key (theirs are about 73 characters). */
export const AUTO_SAVE_MIN_KEY = 20;
/** How long typing must stop before a typed OpenRouter key is checked. */
export const AUTO_SAVE_DELAY_MS = 800;

/**
 * Whether the key field saves on its own (change `improve-agilo-setup`, D4):
 * with OpenRouter only, which needs nothing but the key, once the text is
 * long enough to be a whole key.
 */
export function autoSaveKey(provider: AgiloProvider, key: string): boolean {
  return provider === 'openrouter' && key.trim().length >= AUTO_SAVE_MIN_KEY;
}

/** The placeholder of the key field: say what an empty field does. */
export function keyPlaceholder(settings: AgiloSettingsView | null): string {
  return settings?.has_key ? 'Stored: leave empty to keep it' : 'sk-…  (empty for a local server)';
}

export async function loadAgiloSettings(): Promise<AgiloSettingsView> {
  return invoke<AgiloSettingsView>('agilo_settings_get');
}

export async function saveAgiloSettings(form: AgiloForm): Promise<AgiloSettingsView> {
  return invoke<AgiloSettingsView>('agilo_settings_set', agiloSaveArgs(form));
}
