import { describe, expect, it } from 'vitest';
import { AGENT_COMMANDS, AGENT_LABELS, AGENT_LOGIN_HINTS, panelView, pickAgent } from './status';
import type { AgentInfo } from './types';

const agents: AgentInfo[] = [
  { agent: 'opencode', available: true, logged_in: true },
  { agent: 'claude', available: false, reason: 'not found' },
  { agent: 'agilo', available: true, logged_in: false },
  { agent: 'codex', available: true, logged_in: true },
  { agent: 'antigravity', available: true, logged_in: false },
];

describe('codex and antigravity agent metadata', () => {
  it('labels, commands and sign-in hints', () => {
    expect(AGENT_LABELS.codex).toBe('Codex');
    expect(AGENT_LABELS.antigravity).toBe('Antigravity');
    expect(AGENT_COMMANDS.codex).toBe('codex-acp');
    expect(AGENT_COMMANDS.antigravity).toBe('agy');
    expect(AGENT_LOGIN_HINTS.codex).toBe('codex login');
    expect(AGENT_LOGIN_HINTS.antigravity).toBe('agy');
  });

  it('picks and keeps the new agents', () => {
    expect(pickAgent(agents, 'codex')).toBe('codex');
    expect(pickAgent(agents, 'antigravity')).toBe('antigravity');
    expect(panelView({ connection: 'connected', agents, selected: 'codex' })).toBe('ready');
    expect(panelView({ connection: 'connected', agents, selected: 'antigravity' })).toBe('not_logged_in');
  });
});

describe('AGENT_LABELS', () => {
  it('names Claude as the Agent SDK branding rules ask, not after the Claude Code program', () => {
    expect(AGENT_LABELS.claude).toBe('Claude Agent');
  });
});
