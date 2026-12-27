import { describe, expect, it } from 'vitest';
import { AGENT_LABELS } from './status';

describe('AGENT_LABELS', () => {
  it('names Claude as the Agent SDK branding rules ask, not after the Claude Code program', () => {
    expect(AGENT_LABELS.claude).toBe('Claude Agent');
  });
});
