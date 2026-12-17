import { describe, expect, it } from 'vitest';
import { panelView, pickAgent } from './status';
import type { AgentInfo } from './types';
import { keyPlaceholder, voloFormError, voloSaveArgs } from './volo';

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
