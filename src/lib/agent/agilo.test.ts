import { describe, expect, it } from 'vitest';
import { panelView, pickAgent } from './status';
import type { AgentInfo } from './types';
import {
  OPENROUTER_BASE_URL,
  initialProvider,
  isOpenRouter,
  keyPlaceholder,
  openRouterForm,
  agiloFormError,
  agiloSaveArgs,
  autoSaveKey,
  storedKeyFits,
  AUTO_SAVE_MIN_KEY,
  type AgiloSettingsView,
} from './agilo';

const form = { baseUrl: 'https://api.openai.com/v1', model: 'gpt-4.1-mini', apiKey: '', clearKey: false };

describe('agiloFormError', () => {
  it('accepts http and https base URLs with a model', () => {
    expect(agiloFormError(form)).toBeNull();
    expect(agiloFormError({ ...form, baseUrl: ' http://localhost:11434/v1 ' })).toBeNull();
  });

  it('refuses a base URL without a scheme and an empty model', () => {
    expect(agiloFormError({ ...form, baseUrl: 'api.openai.com' })).toMatch(/https:\/\//);
    expect(agiloFormError({ ...form, model: '  ' })).toMatch(/model/);
  });
});

describe('OpenRouter', () => {
  const stored = (base_url: string, model = 'm137', has_key = true): AgiloSettingsView => ({ base_url, model, has_key, configured: true });

  it('opens on OpenRouter unless another API is set up', () => {
    expect(initialProvider(null)).toBe('openrouter');
    expect(initialProvider({ base_url: 'https://api.openai.com/v1', model: '', has_key: false, configured: false })).toBe('openrouter');
    expect(initialProvider(stored('http://localhost:11434/v1'))).toBe('other');
    expect(initialProvider(stored(OPENROUTER_BASE_URL))).toBe('openrouter');
    expect(isOpenRouter('https://openrouter.ai/api/v1/')).toBe(true);
    expect(isOpenRouter('not a url')).toBe(false);
  });

  it('fills the base URL and keeps a model chosen on OpenRouter', () => {
    expect(openRouterForm(null, 'sk-or-137')).toEqual({ baseUrl: OPENROUTER_BASE_URL, model: 'openrouter/auto', apiKey: 'sk-or-137', clearKey: false });
    expect(openRouterForm(stored(OPENROUTER_BASE_URL, 'x/model-137'), '').model).toBe('x/model-137');
    expect(openRouterForm(stored('https://api.openai.com/v1', 'gpt-137'), 'k').model).toBe('openrouter/auto');
  });

  it('asks for a key unless one is stored', () => {
    expect(agiloFormError(openRouterForm(null, ''))).toMatch(/OpenRouter API key/);
    expect(agiloFormError(openRouterForm(null, ''), true)).toBeNull();
    expect(agiloFormError(openRouterForm(null, 'sk-or-137'))).toBeNull();
    expect(agiloFormError(openRouterForm(null, '', true), true)).toMatch(/OpenRouter API key/);
  });
});

describe('agiloSaveArgs', () => {
  it('sends no key when the field is empty, so the stored one is kept', () => {
    expect(agiloSaveArgs({ ...form, model: ' m137 ' })).toEqual({ baseUrl: 'https://api.openai.com/v1', model: 'm137', apiKey: null, clearKey: false });
  });

  it('sends a typed key, trimmed', () => {
    expect(agiloSaveArgs({ ...form, apiKey: ' sk-137 ' }).apiKey).toBe('sk-137');
  });

  it('sends no key when the stored one is to be removed', () => {
    expect(agiloSaveArgs({ ...form, apiKey: 'sk-137', clearKey: true })).toMatchObject({ apiKey: null, clearKey: true });
  });
});

describe('keyPlaceholder', () => {
  it('says what an empty field does', () => {
    expect(keyPlaceholder({ base_url: '', model: '', has_key: true, configured: true })).toMatch(/keep/);
    expect(keyPlaceholder(null)).toMatch(/local server/);
  });
});

describe('Agilo in the panel', () => {
  const agilo: AgentInfo = { agent: 'agilo', available: true, logged_in: false };
  const opencode: AgentInfo = { agent: 'opencode', available: false, reason: 'not found' };

  it('is picked when it is the only agent, and asks to be set up', () => {
    expect(pickAgent([opencode, agilo], null)).toBe('agilo');
    expect(panelView({ connection: 'connected', agents: [opencode, agilo], selected: 'agilo' })).toBe('not_logged_in');
  });

  it('is ready once set up', () => {
    expect(panelView({ connection: 'connected', agents: [opencode, { ...agilo, logged_in: true }], selected: 'agilo' })).toBe('ready');
  });
});

describe('storedKeyFits', () => {
  const view = (base_url: string, has_key: boolean) => ({ base_url, model: 'm', has_key, configured: true });

  it('shows a stored key only for the provider it belongs to', () => {
    expect(storedKeyFits(view('https://openrouter.ai/api/v1', true), 'openrouter')).toBe(true);
    expect(storedKeyFits(view('https://openrouter.ai/api/v1', true), 'other')).toBe(false);
    expect(storedKeyFits(view('https://api.openai.com/v1', true), 'other')).toBe(true);
    expect(storedKeyFits(view('https://api.openai.com/v1', true), 'openrouter')).toBe(false);
    expect(storedKeyFits(view('https://api.openai.com/v1', false), 'other')).toBe(false);
    expect(storedKeyFits(null, 'openrouter')).toBe(false);
  });
});

describe('autoSaveKey', () => {
  it('saves a whole OpenRouter key on its own, nothing else', () => {
    expect(autoSaveKey('openrouter', 'sk-or-v1-' + '0'.repeat(64))).toBe(true);
    expect(autoSaveKey('openrouter', ` ${'x'.repeat(AUTO_SAVE_MIN_KEY)} `)).toBe(true);
    expect(autoSaveKey('openrouter', 'sk-or-v1-137')).toBe(false);
    expect(autoSaveKey('other', 'sk-or-v1-' + '0'.repeat(64))).toBe(false);
  });
});
