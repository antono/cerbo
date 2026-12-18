import { describe, expect, it } from 'vitest';
import { panelView, pickAgent } from './status';
import type { AgentInfo } from './types';
import {
  OPENROUTER_BASE_URL,
  initialProvider,
  isOpenRouter,
  keyPlaceholder,
  openRouterForm,
  voloFormError,
  voloSaveArgs,
  type VoloSettingsView,
} from './volo';

const form = { baseUrl: 'https://api.openai.com/v1', model: 'gpt-4.1-mini', apiKey: '', clearKey: false };

describe('voloFormError', () => {
  it('accepts http and https base URLs with a model', () => {
    expect(voloFormError(form)).toBeNull();
    expect(voloFormError({ ...form, baseUrl: ' http://localhost:11434/v1 ' })).toBeNull();
  });

  it('refuses a base URL without a scheme and an empty model', () => {
    expect(voloFormError({ ...form, baseUrl: 'api.openai.com' })).toMatch(/https:\/\//);
    expect(voloFormError({ ...form, model: '  ' })).toMatch(/model/);
  });
});

describe('OpenRouter', () => {
  const stored = (base_url: string, model = 'm137', has_key = true): VoloSettingsView => ({ base_url, model, has_key, configured: true });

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
    expect(voloFormError(openRouterForm(null, ''))).toMatch(/OpenRouter API key/);
    expect(voloFormError(openRouterForm(null, ''), true)).toBeNull();
    expect(voloFormError(openRouterForm(null, 'sk-or-137'))).toBeNull();
    expect(voloFormError(openRouterForm(null, '', true), true)).toMatch(/OpenRouter API key/);
  });
});

describe('voloSaveArgs', () => {
  it('sends no key when the field is empty, so the stored one is kept', () => {
    expect(voloSaveArgs({ ...form, model: ' m137 ' })).toEqual({ baseUrl: 'https://api.openai.com/v1', model: 'm137', apiKey: null, clearKey: false });
  });

  it('sends a typed key, trimmed', () => {
    expect(voloSaveArgs({ ...form, apiKey: ' sk-137 ' }).apiKey).toBe('sk-137');
  });

  it('sends no key when the stored one is to be removed', () => {
    expect(voloSaveArgs({ ...form, apiKey: 'sk-137', clearKey: true })).toMatchObject({ apiKey: null, clearKey: true });
  });
});

describe('keyPlaceholder', () => {
  it('says what an empty field does', () => {
    expect(keyPlaceholder({ base_url: '', model: '', has_key: true, configured: true })).toMatch(/keep/);
    expect(keyPlaceholder(null)).toMatch(/local server/);
  });
});

describe('Volo in the panel', () => {
  const volo: AgentInfo = { agent: 'volo', available: true, logged_in: false };
  const opencode: AgentInfo = { agent: 'opencode', available: false, reason: 'not found' };

  it('is picked when it is the only agent, and asks to be set up', () => {
    expect(pickAgent([opencode, volo], null)).toBe('volo');
    expect(panelView({ connection: 'connected', agents: [opencode, volo], selected: 'volo' })).toBe('not_logged_in');
  });

  it('is ready once set up', () => {
    expect(panelView({ connection: 'connected', agents: [opencode, { ...volo, logged_in: true }], selected: 'volo' })).toBe('ready');
  });
});
