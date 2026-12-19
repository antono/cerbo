/**
 * The agent's MCP servers and the vault's switches (change
 * `agent-mcp-switches`): what `vault_agent_mcp_list` answers.
 */

export type McpSource = { kind: 'claude_user' } | { kind: 'claude_plugin'; plugin: string } | { kind: 'opencode' };

export interface McpServer {
  name: string;
  source: McpSource;
  /** `stdio`, `http` or `sse`. */
  transport: string;
  enabled: boolean;
}

export function parseMcpServers(value: unknown): McpServer[] {
  const raw = (value as { servers?: unknown } | null)?.servers;
  if (!Array.isArray(raw)) return [];
  return raw
    .filter((s): s is Record<string, unknown> => !!s && typeof s === 'object' && typeof (s as { name?: unknown }).name === 'string')
    .map((s) => ({
      name: s.name as string,
      source: parseSource(s.source),
      transport: typeof s.transport === 'string' ? s.transport : 'stdio',
      enabled: s.enabled === true,
    }));
}

function parseSource(value: unknown): McpSource {
  const v = value as { kind?: unknown; plugin?: unknown } | null;
  if (v?.kind === 'claude_plugin' && typeof v.plugin === 'string') return { kind: 'claude_plugin', plugin: v.plugin };
  if (v?.kind === 'opencode') return { kind: 'opencode' };
  return { kind: 'claude_user' };
}

/** Where a server comes from, in words. */
export function mcpSourceLabel(source: McpSource): string {
  switch (source.kind) {
    case 'claude_plugin':
      return `Claude plugin ${source.plugin}`;
    case 'opencode':
      return 'OpenCode';
    default:
      return 'Claude user';
  }
}

/** The line under the heading: how many are on. */
export function mcpSummary(servers: readonly McpServer[]): string {
  if (servers.length === 0) return 'None in this computer’s setup';
  const on = servers.filter((s) => s.enabled).length;
  return on === 0 ? `All ${servers.length} off` : `${on} of ${servers.length} on`;
}
