/**
 * Git credentials in the settings (spec `vault-git-credentials`, "Forget
 * credentials"). The desktop layer answers with host names and a stored flag
 * only: a token never reaches the webview.
 */

/** One remote host of the registered vaults. */
export interface HostCredentials {
  /** The store key, `https://<host>`. */
  host: string;
  /** Names of the git-backed vaults whose remote is on this host. */
  vaults: string[];
  stored: boolean;
}

/** What `git_credentials_overview` answers. */
export interface CredentialsOverview {
  /** Whether an OS credential store is available. */
  available: boolean;
  error: string | null;
  hosts: HostCredentials[];
}

/** What `git_logout` answers. */
export interface LogoutReport {
  host: string;
  removed: boolean;
}

export type Invoke = <T>(command: string, args?: Record<string, unknown>) => Promise<T>;

/** `https://forge.example` → `forge.example`, as the person typed it. */
export function hostLabel(host: string): string {
  return host.replace(/^https?:\/\//, '');
}

/** The line under the list: why nothing can be remembered, or an empty state. */
export function overviewNote(overview: CredentialsOverview): string | null {
  if (!overview.available) {
    return `No credential store is available${overview.error ? ` (${overview.error})` : ''}: tokens are used for one operation and not remembered.`;
  }
  if (overview.error) return `The credential store could not be read: ${overview.error}`;
  if (overview.hosts.length === 0) return 'No vault has a remote yet.';
  return null;
}

export function loadOverview(invoke: Invoke): Promise<CredentialsOverview> {
  return invoke<CredentialsOverview>('git_credentials_overview');
}

/**
 * Forget the stored credentials for `host` and return the overview with that
 * host marked as not stored.
 */
export async function forgetHost(invoke: Invoke, overview: CredentialsOverview, host: string): Promise<{ overview: CredentialsOverview; report: LogoutReport }> {
  const report = await invoke<LogoutReport>('git_logout', { host });
  const hosts = overview.hosts.map((h) => (h.host === report.host ? { ...h, stored: false } : h));
  return { overview: { ...overview, hosts }, report };
}

/** The message after a forget. */
export function logoutMessage(report: LogoutReport): string {
  return report.removed
    ? `Forgot the credentials for ${hostLabel(report.host)}. The next push or fetch asks again.`
    : `No credentials were stored for ${hostLabel(report.host)}.`;
}
