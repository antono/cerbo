import { execFileSync, spawn, type ChildProcess } from 'node:child_process';
import { chmodSync, existsSync, mkdirSync, readFileSync, rmSync, writeFileSync, appendFileSync } from 'node:fs';
import { createServer, connect } from 'node:net';
import { dirname, join } from 'node:path';
import { userInfo } from 'node:os';
import { sessionRoot } from '../../session.ts';

/**
 * A throwaway `sshd` for the SSH remote specs (change `add-ssh-remotes`,
 * task 6.3), run as the current user on 127.0.0.1 like the Rust test
 * `core/tests/vault_git_ssh.rs`. Cerbo's key folder in a session is
 * `<root>/ssh` (`CERBO_SSH_DIR`, set by `session.ts`), never `~/.ssh`.
 */

function which(program: string): string | null {
  try {
    return execFileSync('sh', ['-c', `command -v ${program}`], { encoding: 'utf8' }).trim() || null;
  } catch {
    return null;
  }
}

function keygen(path: string, kind: string, passphrase: string): void {
  rmSync(path, { force: true });
  rmSync(`${path}.pub`, { force: true });
  execFileSync('ssh-keygen', ['-q', '-t', kind, '-N', passphrase, '-C', 'cerbo-e2e', '-f', path], { stdio: 'ignore' });
}

async function freePort(): Promise<number> {
  return new Promise((resolve, reject) => {
    const server = createServer();
    server.once('error', reject);
    server.listen(0, '127.0.0.1', () => {
      const port = (server.address() as { port: number }).port;
      server.close(() => resolve(port));
    });
  });
}

async function listening(port: number): Promise<boolean> {
  return new Promise((resolve) => {
    const socket = connect(port, '127.0.0.1');
    socket.once('connect', () => {
      socket.destroy();
      resolve(true);
    });
    socket.once('error', () => resolve(false));
  });
}

/** Cerbo's SSH folder in this session (its `~/.ssh`). */
export const clientSshDir = () => join(sessionRoot(), 'ssh');

export class SshServer {
  private constructor(
    readonly dir: string,
    readonly port: number,
    private readonly child: ChildProcess,
  ) {}

  /** Start one, or `null` when `sshd` or `ssh-keygen` is not on PATH (outside `devenv shell`). */
  static async start(): Promise<SshServer | null> {
    const sshd = which('sshd');
    const gitBin = which('git');
    if (!sshd || !gitBin || !which('ssh-keygen')) return null;
    const dir = join(sessionRoot(), 'sshd');
    mkdirSync(join(dir, 'bin'), { recursive: true });
    mkdirSync(clientSshDir(), { recursive: true, mode: 0o700 });
    keygen(join(dir, 'host_key'), 'ed25519', '');
    // Every command runs with git on PATH, whatever the login shell sets up.
    const force = join(dir, 'bin', 'force');
    writeFileSync(
      force,
      `#!/bin/sh\nexport PATH="${dirname(gitBin)}:/usr/bin:/bin"\nexec sh -c "$SSH_ORIGINAL_COMMAND"\n`,
    );
    chmodSync(force, 0o755);
    writeFileSync(join(dir, 'authorized_keys'), '');
    const port = await freePort();
    writeFileSync(
      join(dir, 'sshd_config'),
      [
        `Port ${port}`,
        'ListenAddress 127.0.0.1',
        `HostKey ${dir}/host_key`,
        `AuthorizedKeysFile ${dir}/authorized_keys`,
        `PidFile ${dir}/sshd.pid`,
        'StrictModes no',
        'UsePAM no',
        'PasswordAuthentication no',
        'KbdInteractiveAuthentication no',
        'MaxAuthTries 50',
        `ForceCommand ${force}`,
        '',
      ].join('\n'),
    );
    const child = spawn(sshd, ['-D', '-e', '-f', join(dir, 'sshd_config')], { stdio: 'ignore' });
    for (let i = 0; i < 100; i++) {
      if (await listening(port)) return new SshServer(dir, port, child);
      await new Promise((r) => setTimeout(r, 50));
    }
    child.kill();
    throw new Error('sshd did not start listening');
  }

  stop(): void {
    this.child.kill();
  }

  /** `ssh://<user>@127.0.0.1:<port><path>`. */
  url(path: string): string {
    return `ssh://${userInfo().username}@127.0.0.1:${this.port}${path}`;
  }

  /** The host key's fingerprint as OpenSSH shows it: `SHA256:…`. */
  fingerprint(): string {
    const out = execFileSync('ssh-keygen', ['-l', '-E', 'sha256', '-f', join(this.dir, 'host_key.pub')], { encoding: 'utf8' });
    return out.split(/\s+/)[1];
  }

  /**
   * A new client key `<clientSshDir>/<file>` the server accepts, encrypted
   * with `passphrase` when one is given. Other key files are removed, so
   * this is the only key Cerbo can offer.
   */
  newClientKey(file: 'id_ed25519' | 'id_ecdsa', passphrase = ''): void {
    for (const name of ['id_ed25519', 'id_ecdsa', 'id_rsa']) {
      rmSync(join(clientSshDir(), name), { force: true });
      rmSync(join(clientSshDir(), `${name}.pub`), { force: true });
    }
    const path = join(clientSshDir(), file);
    keygen(path, file === 'id_ecdsa' ? 'ecdsa' : 'ed25519', passphrase);
    appendFileSync(join(this.dir, 'authorized_keys'), readFileSync(`${path}.pub`, 'utf8'));
  }
}

/** Cerbo's `known_hosts` in this session ('' when it has none). */
export function knownHosts(): string {
  const path = join(clientSshDir(), 'known_hosts');
  return existsSync(path) ? readFileSync(path, 'utf8') : '';
}

export function forgetHosts(): void {
  rmSync(join(clientSshDir(), 'known_hosts'), { force: true });
}
