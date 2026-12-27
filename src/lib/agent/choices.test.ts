import { describe, expect, it } from 'vitest';
import { AGENT_DEFAULT, canChoose, choiceOf, filterOptions, sessionOptions, settingsOptions, storedDefault, toStored } from './choices';
import { buildSessionView } from './feed';
import type { AgentChoice, AgentOptionsInfo, SessionEvent } from './types';

const model: AgentChoice = {
  id: 'model',
  kind: 'model',
  current: 'sonnet',
  values: [
    { value: 'default', name: 'Default (recommended)', description: 'Opus' },
    { value: 'sonnet', name: 'Sonnet' },
    { value: 'x/model-137', name: 'Model 137' },
  ],
};
const effort: AgentChoice = { id: 'effort', kind: 'effort', current: 'high', values: [{ value: 'high', name: 'High' }] };

describe('choices', () => {
  it('finds a choice by kind', () => {
    expect(choiceOf([model, effort], 'effort')?.id).toBe('effort');
    expect(choiceOf([model], 'effort')).toBeNull();
    expect(choiceOf(null, 'model')).toBeNull();
  });

  it('lists session options with ids as hints and keeps an unlisted current value', () => {
    const options = sessionOptions(model);
    expect(options[2]).toEqual({ value: 'x/model-137', label: 'Model 137', hint: 'x/model-137' });
    expect(options[0].hint).toBe('Opus');
    const odd = sessionOptions({ ...model, current: 'gone' });
    expect(odd[0]).toEqual({ value: 'gone', label: 'gone' });
  });

  it("starts the settings with the agent's default and keeps a stored value the agent dropped", () => {
    const info: AgentOptionsInfo = { choices: [model], defaults: { model: 'old-137' }, known: true };
    const options = settingsOptions(info, 'model');
    expect(options[0].value).toBe(AGENT_DEFAULT);
    expect(options.map((o) => o.value)).toEqual([AGENT_DEFAULT, 'default', 'sonnet', 'x/model-137', 'old-137']);
    expect(storedDefault(info, 'model')).toBe('old-137');
    expect(storedDefault(info, 'effort')).toBe(AGENT_DEFAULT);
    expect(settingsOptions(null, 'effort')).toHaveLength(1);
    expect(toStored(AGENT_DEFAULT)).toBeUndefined();
    expect(toStored('sonnet')).toBe('sonnet');
  });

  it('filters by name, id or hint', () => {
    const options = sessionOptions(model);
    expect(filterOptions(options, '137').map((o) => o.value)).toEqual(['x/model-137']);
    expect(filterOptions(options, 'opus').map((o) => o.value)).toEqual(['default']);
    expect(filterOptions(options, '  ')).toHaveLength(3);
  });

  it('finds a model by service and name in any order, with prefixes and fuzzy typos', () => {
    const catalogue = sessionOptions({
      id: 'model',
      kind: 'model',
      current: undefined,
      values: [
        { value: 'deepseek/deepseek-v4.1-flash', name: 'DeepSeek / DeepSeek V4.1 Flash' },
        { value: 'google-vertex/deepseek-v4.1-flash', name: 'Vertex / DeepSeek V4.1 Flash' },
        { value: 'openrouter/deepseek/deepseek-v4.1-flash', name: 'OpenRouter / DeepSeek V4.1 Flash' },
        { value: 'opencode/deepseek-v4.1-flash', name: 'OpenCode / DeepSeek V4.1 Flash' },
        { value: 'opencode-go/deepseek-v4.1-flash', name: 'OpenCode Go / DeepSeek V4.1 Flash' },
        { value: 'opencode-go/claude-sonnet-5', name: 'OpenCode Go / Claude Sonnet 5' },
        { value: 'openai/gpt-5', name: 'OpenAI / GPT-5' },
      ],
    });
    const ids = (q: string) => filterOptions(catalogue, q).map((o) => o.value);
    expect(ids('go deepseek')).toEqual(['opencode-go/deepseek-v4.1-flash']);
    expect(ids('deeps go')).toEqual(['opencode-go/deepseek-v4.1-flash']);
    expect(ids('deepsek go')).toEqual(['opencode-go/deepseek-v4.1-flash']);
    expect(ids('go claude')).toEqual(['opencode-go/claude-sonnet-5']);
    expect(ids('router deep')).toEqual(['openrouter/deepseek/deepseek-v4.1-flash']);
    expect(ids('gpt5')).toEqual(['openai/gpt-5']);
    expect(ids('open go')).toEqual(['opencode-go/deepseek-v4.1-flash', 'opencode-go/claude-sonnet-5']);
    expect(ids('deepseek')).toEqual([
      'deepseek/deepseek-v4.1-flash',
      'google-vertex/deepseek-v4.1-flash',
      'openrouter/deepseek/deepseek-v4.1-flash',
      'opencode/deepseek-v4.1-flash',
      'opencode-go/deepseek-v4.1-flash',
    ]);
    expect(ids('nothing-like-this')).toEqual([]);
  });

  it('only lets a running session choose', () => {
    expect(canChoose('idle')).toBe(true);
    expect(canChoose('working')).toBe(true);
    expect(canChoose('ended')).toBe(false);
    expect(canChoose(null)).toBe(false);
  });

  it('takes the last options event of the feed, without a feed row', () => {
    const events: SessionEvent[] = [
      { seq: 1, at: '', body: { type: 'options', choices: [model] } },
      { seq: 2, at: '', body: { type: 'agent_text', text: 'hi' } },
      { seq: 3, at: '', body: { type: 'options', choices: [model, effort] } },
    ];
    const view = buildSessionView(events);
    expect(view.choices).toEqual([model, effort]);
    expect(view.items).toHaveLength(1);
    expect(buildSessionView([]).choices).toBeNull();
  });
});
