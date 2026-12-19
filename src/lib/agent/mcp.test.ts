import { describe, expect, it } from 'vitest';
import { mcpSourceLabel, mcpSummary, parseMcpServers } from './mcp';

describe('parseMcpServers', () => {
  it('reads what vault_agent_mcp_list answers', () => {
    const servers = parseMcpServers({
      servers: [
        { name: 'mcphub', source: { kind: 'claude_plugin', plugin: 'hm' }, transport: 'http', claude_name: 'plugin:hm:mcphub', enabled: true },
        { name: 'notes', source: { kind: 'claude_user' }, transport: 'stdio', enabled: false },
        { source: { kind: 'opencode' } },
      ],
    });
    expect(servers).toEqual([
      { name: 'mcphub', source: { kind: 'claude_plugin', plugin: 'hm' }, transport: 'http', enabled: true },
      { name: 'notes', source: { kind: 'claude_user' }, transport: 'stdio', enabled: false },
    ]);
    expect(parseMcpServers(null)).toEqual([]);
  });
});

describe('labels', () => {
  it('names the source and counts the switches', () => {
    expect(mcpSourceLabel({ kind: 'claude_plugin', plugin: 'hm' })).toBe('Claude plugin hm');
    expect(mcpSourceLabel({ kind: 'opencode' })).toBe('OpenCode');
    const s = (enabled: boolean) => ({ name: 'x', source: { kind: 'claude_user' as const }, transport: 'stdio', enabled });
    expect(mcpSummary([])).toBe('None in this computer’s setup');
    expect(mcpSummary([s(false), s(false)])).toBe('All 2 off');
    expect(mcpSummary([s(true), s(false), s(false)])).toBe('1 of 3 on');
  });
});
