// Per-session isolation: every spec file gets its own temp XDG dirs and, for
// specs under specs/vault/ and specs/editor/, its own copy of test-vault.cerbo/
// (specs/editor/ also gets the generated 137 KB page from fixtures/). The app is launched
// through a wrapper script because WebKitWebDriver starts the binary itself
// and its environment is shared by all sessions.
import { execFileSync } from 'node:child_process';
import { chmodSync, cpSync, existsSync, mkdirSync, mkdtempSync, readFileSync, realpathSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { basename, dirname, join, resolve, sep } from 'node:path';
import { writeLargePage } from './fixtures/large-page.ts';
import { DATABASE_VIEWER_SPEC, writeDatabaseFixture } from './fixtures/database.ts';
import { ATTACHMENT_VIEWERS_SPEC, EDITOR_IMAGES_SPEC, writeAttachmentsFixture } from './fixtures/attachments.ts';
import { OBJECT_TREE_SPEC, writeObjectTreeFixture } from './fixtures/object-tree.ts';
import { ONTOLOGY_VIEWER_SPEC, writeOntologyFixture } from './fixtures/ontology.ts';
import { DATABASE_COLUMN_SEMANTICS_SPEC, writeColumnSemanticsFixture } from './fixtures/database-column-semantics.ts';
import { CANVAS_VIEWER_SPEC, writeCanvasFixture } from './fixtures/canvas.ts';

const repoRoot = resolve(import.meta.dirname, '..');

export const FIXTURE_VAULT_ID = '00000000-0000-4000-8000-000000000137';
export const FIXTURE_VAULT_NAME = 'E2E Vault';
// A second vault with the same name as the fixture vault, at a path too long
// for its selector row (spec `vault-selector`: same name, long path).
export const LONG_PATH_VAULT_ID = '00000000-0000-4000-8000-000000000138';
export const LONG_PATH_VAULT_DIR = 'vault-137-long.cerbo';

export function desktopBinary(): string {
  const bin = resolve(repoRoot, process.env.CERBO_DESKTOP_BIN ?? 'result/bin/cerbo-desktop');
  if (!existsSync(bin)) {
    throw new Error(`cerbo-desktop binary not found at ${bin}; run \`nix build .#cerbo-desktop\` or set CERBO_DESKTOP_BIN`);
  }
  return bin;
}

/** The first existing file among `candidates`, or undefined. */
function firstExisting(candidates: (string | undefined)[]): string | undefined {
  return candidates.find((c): c is string => !!c && existsSync(c));
}

/** Where cargo puts the binaries: `$CARGO_TARGET_DIR` or `target/`, `release` before `debug`. */
function cargoDirs(): string[] {
  const target = resolve(repoRoot, process.env.CARGO_TARGET_DIR ?? 'target');
  return [join(target, 'release'), join(target, 'debug')];
}

/**
 * The daemon the app starts: `$CERBOID_BIN`, else the one beside the desktop
 * binary, else `result-cerboid/bin/cerboid` (`nix build .#cerboid -o
 * result-cerboid`), else a cargo build.
 */
export function daemonBinary(): string {
  const found = firstExisting([
    process.env.CERBOID_BIN ? resolve(repoRoot, process.env.CERBOID_BIN) : undefined,
    join(dirname(desktopBinary()), 'cerboid'),
    join(repoRoot, 'result-cerboid', 'bin', 'cerboid'),
    ...cargoDirs().map((d) => join(d, 'cerboid')),
  ]);
  if (!found) {
    throw new Error('cerboid not found; run `nix build .#cerboid -o result-cerboid` or set CERBOID_BIN');
  }
  return found;
}

/**
 * The scripted fake ACP agent (`cerbo-fake-agent`, built by the `cerbo`
 * package: `cargo build -p cerbo --bins`). It stands in for OpenCode.
 */
export function fakeAgentBinary(): string {
  const found = firstExisting([
    process.env.CERBO_E2E_FAKE_AGENT ? resolve(repoRoot, process.env.CERBO_E2E_FAKE_AGENT) : undefined,
    join(dirname(desktopBinary()), 'cerbo-fake-agent'),
    ...cargoDirs().map((d) => join(d, 'cerbo-fake-agent')),
  ]);
  if (!found) {
    throw new Error('cerbo-fake-agent not found; run `cargo build -p cerbo --bins` or set CERBO_E2E_FAKE_AGENT');
  }
  return found;
}

/** Spec files whose name holds this get Agilo as their only agent. */
const AGILO_SPEC = 'agilo';
/** Spec files whose name holds this get Codex and Antigravity as scripted agents. */
export const CODEX_ANTIGRAVITY_SPEC = 'codex-antigravity';
/** Spec files whose name holds this get the daemon as on Android: Agilo its
 * only agent, running in the daemon's own process. */
const AGILO_IN_PROCESS_SPEC = 'agilo-in-process';
/** Clone specs: each stage of a local clone held long enough to be seen (change `clone-progress`). */
const CLONE_PROGRESS_SPEC = 'clone-vault';
const CLONE_PROGRESS_DELAY_MS = 700;

/**
 * Agilo, the built-in agent (`cerbo-agilo`): `$CERBO_E2E_AGILO`, else beside the
 * daemon (the Nix package of `cerboid` installs it there), else a cargo build
 * (`cargo build -p cerboid --bins`).
 */
export function agiloBinary(daemonBin: string): string {
  const found = firstExisting([
    process.env.CERBO_E2E_AGILO ? resolve(repoRoot, process.env.CERBO_E2E_AGILO) : undefined,
    join(dirname(realpathSync(daemonBin)), 'cerbo-agilo'),
    join(dirname(daemonBin), 'cerbo-agilo'),
    ...cargoDirs().map((d) => join(d, 'cerbo-agilo')),
  ]);
  if (!found) {
    throw new Error('cerbo-agilo not found; run `nix build .#cerboid -o result-cerboid` or set CERBO_E2E_AGILO');
  }
  return found;
}

/** Real bubblewrap, when `$CERBO_BWRAP` names one that can create a sandbox here. */
function usableBwrap(): string | undefined {
  const bwrap = process.env.CERBO_BWRAP;
  if (!bwrap || !existsSync(bwrap)) return undefined;
  try {
    execFileSync(bwrap, ['--unshare-all', '--ro-bind', '/', '/', 'true'], { stdio: 'ignore' });
    return bwrap;
  } catch {
    return undefined;
  }
}

/**
 * Write the fixture vault's objects in the old `.cerbo/` layout at `vaultDir`,
 * whichever layout `test-vault.cerbo/` itself has.
 */
export function writeOldLayoutVault(vaultDir: string): void {
  const fixture = join(repoRoot, 'test-vault.cerbo');
  const objects = firstExisting([join(fixture, 'vault'), join(fixture, '.cerbo', 'objects')]);
  if (!objects) throw new Error(`no objects in ${fixture}`);
  const cerboDir = join(vaultDir, '.cerbo');
  mkdirSync(cerboDir, { recursive: true });
  cpSync(objects, join(cerboDir, 'objects'), { recursive: true });
  writeFileSync(join(cerboDir, 'vault.toml'), `id = "${FIXTURE_VAULT_ID}"\n`);
  writeFileSync(join(vaultDir, '.gitignore'), '/cerbo/\n/.cerbo/trash/\n');
}

export interface Session {
  root: string;
  launcher: string;
  /** Whether the agent runs in a real bubblewrap sandbox. */
  sandboxed: boolean;
}

/** The agent specs: `agent-*.e2e.ts` run with the fake agent, except `*no-agent*`. */
export const NO_AGENT_SPEC = 'no-agent';
/** Spec files whose name holds this get an OpenCode setup with MCP servers. */
export const MCP_SPEC = 'mcp-switches';
/** Spec files whose name holds this get an OpenCode provider config (a file-backed API key, no auth.json). */
export const PROVIDER_CONFIG_SPEC = 'opencode-provider';

/** The temp root of the session this worker runs (set by `createSession`). */
export function sessionRoot(): string {
  const root = process.env.CERBO_E2E_ROOT;
  if (!root) throw new Error('no e2e session: CERBO_E2E_ROOT is not set');
  return root;
}

/** Whether this session's agent runs in the real bubblewrap sandbox. */
export function sessionSandboxed(): boolean {
  return process.env.CERBO_E2E_SANDBOXED === '1';
}

/** The vault the fixture copies to `<root>/vault.cerbo` (spec `vault-folder-name`). */
export function sessionVaultDir(): string {
  return join(sessionRoot(), 'vault.cerbo');
}

/**
 * Tell the fake agent what to do in its next sessions: the script lives in the
 * agent's home under the daemon's data directory. Each session starts a new
 * agent process, which reads the file once at start.
 */
export function writeAgentScript(script: unknown, agent: 'opencode' | 'codex' | 'antigravity' = 'opencode'): void {
  const home = join(sessionRoot(), 'data', 'cerbo', 'agents', agent, 'home');
  mkdirSync(home, { recursive: true });
  writeFileSync(join(home, 'fake-acp-script.json'), JSON.stringify(script));
}

/** Make `dir` its own repository, its files committed, on a detached HEAD no branch claims alone. */
function detachedOwnRepository(dir: string): void {
  const git = (...args: string[]) =>
    execFileSync('git', ['-C', dir, '-c', 'user.name=E2E', '-c', 'user.email=e2e@example.com', ...args], {
      env: { ...process.env, GIT_CONFIG_NOSYSTEM: '1', GIT_CONFIG_GLOBAL: '/dev/null' },
      stdio: 'ignore',
    });
  git('init', '--quiet', '--initial-branch=notes');
  git('add', '--all');
  git('commit', '--quiet', '--message=my notes');
  git('branch', 'drafts');
  git('checkout', '--quiet', '--detach');
}

/**
 * `vault-git-*` specs (change `add-vault-git`, group 9): the session's copy of
 * the fixture vault is its own repository on `main`, every file committed.
 */
export const VAULT_GIT_SPEC = 'vault-git-';

/**
 * `vault-git-object-history` specs (change `object-types-and-diffs`): the
 * database and attachment fixtures in a git-backed vault.
 */
export const OBJECT_HISTORY_SPEC = 'vault-git-object-history';

/**
 * `vault-git-setup` specs (change `add-git-setup-in-vault-info`): a
 * `vault-git-*` session whose vault is not in git yet, so the spec enables
 * git from Vault info.
 */
export const VAULT_GIT_SETUP_SPEC = 'vault-git-setup';

/** Make `dir` a repository of its own on `main`, its files committed. */
function committedRepository(dir: string): void {
  const git = (...args: string[]) =>
    execFileSync('git', ['-C', dir, '-c', 'user.name=E2E', '-c', 'user.email=e2e@example.com', ...args], {
      env: { ...process.env, GIT_CONFIG_NOSYSTEM: '1', GIT_CONFIG_GLOBAL: '/dev/null' },
      stdio: 'ignore',
    });
  git('init', '--quiet', '--initial-branch=main');
  git('add', '--all');
  git('commit', '--quiet', '--message=vault');
}

/** The id of the vault the `*submodule*` specs fetch (its own `cerbo.toml` holds it). */
export const SUBMODULE_VAULT_ID = '00000000-0000-4000-8000-000000000139';
export const SUBMODULE_VAULT_NAME = 'Project Notes';

/** The code project's checkout of a `*submodule*` spec: cloned without `--recursive`. */
export function submoduleCheckoutDir(): string {
  return join(sessionRoot(), 'checkout');
}

/**
 * `*submodule*` specs (change `add-vault-git`, task 9.6): a copy of the
 * fixture vault, with its own id, committed as a bare repository; a code
 * project holding it as the submodule `notes/`; and a clone of the project
 * made without `--recursive`, so `notes/` is empty. Answers that folder.
 */
function projectWithUnfetchedSubmodule(root: string): string {
  const env = { ...process.env, GIT_CONFIG_NOSYSTEM: '1', GIT_CONFIG_GLOBAL: '/dev/null' };
  const git = (dir: string, ...args: string[]) =>
    execFileSync('git', ['-C', dir, '-c', 'user.name=E2E', '-c', 'user.email=e2e@example.com', '-c', 'protocol.file.allow=always', ...args], {
      env,
      stdio: 'ignore',
    });
  const src = join(root, 'notes-src');
  cpSync(join(repoRoot, 'test-vault.cerbo'), src, { recursive: true });
  const toml = join(src, 'cerbo.toml');
  writeFileSync(toml, readFileSync(toml, 'utf8').replace(FIXTURE_VAULT_ID, SUBMODULE_VAULT_ID));
  committedRepository(src);
  const bare = join(root, 'srv', 'notes.git');
  mkdirSync(dirname(bare), { recursive: true });
  execFileSync('git', ['clone', '--quiet', '--bare', src, bare], { env, stdio: 'ignore' });
  const project = join(root, 'project');
  mkdirSync(project, { recursive: true });
  writeFileSync(join(project, 'main.rs'), 'fn main() {}\n');
  git(project, 'init', '--quiet', '--initial-branch=main');
  git(project, 'add', '--all');
  git(project, 'commit', '--quiet', '--message=Start the project');
  git(project, 'submodule', '--quiet', 'add', bare, 'notes');
  git(project, 'commit', '--quiet', '--message=Add notes submodule');
  const checkout = join(root, 'checkout');
  execFileSync('git', ['clone', '--quiet', project, checkout], { env, stdio: 'ignore' });
  const notes = join(checkout, 'notes');
  mkdirSync(notes, { recursive: true });
  return notes;
}


/**
 * `*vault-storage*` specs (spec `vault-folder-name`): a second copy of the
 * fixture vault, registered at `<root>/elsewhere/Old Notes`, a folder without
 * `.cerbo`, so the desktop asks to rename it before it opens.
 */
export const VAULT_STORAGE_SPEC = 'vault-storage';
export const UNSUFFIXED_VAULT_ID = '00000000-0000-4000-8000-000000000141';
export const UNSUFFIXED_VAULT_NAME = 'Old Notes';

/** The folder of the `*vault-storage*` specs' vault without `.cerbo`. */
export function unsuffixedVaultDir(): string {
  return join(sessionRoot(), 'elsewhere', UNSUFFIXED_VAULT_NAME);
}

/** Cerbo's vault storage in a session: `$XDG_DATA_HOME/cerbo/vaults`. */
export function sessionStorageDir(): string {
  return join(sessionRoot(), 'data', 'cerbo', 'vaults');
}

/** `*leftover-tree*` specs: the vault copy has a `<root>/tree.toml` pinning `archive/2025`. */
export const LEFTOVER_TREE_SPEC = 'leftover-tree';
export const LEFTOVER_TREE_TOML = 'pinned = ["archive/2025"]\n';

export function createSession(specs: string[]): Session {
  const root = mkdtempSync(join(tmpdir(), 'cerbo-e2e-'));
  const configDir = join(root, 'config');
  mkdirSync(join(configDir, 'cerbo'), { recursive: true });
  // Open every session in the wide layout (spec `desktop-responsive-layout`,
  // 1000px and up), where the specs expect docked panels and the full toolbar.
  // The desktop restores this size at start; specs for the medium and narrow
  // layouts resize the window themselves.
  writeFileSync(join(configDir, 'cerbo', 'ui.toml'), `[windowBounds]\nwidth = 1200.0\nheight = 760.0\n`);

  const inDir = (dir: string) => specs.some((s) => s.includes(`${sep}specs${sep}${dir}${sep}`));
  const vaultGit = specs.some((s) => basename(s).startsWith(VAULT_GIT_SPEC));
  if (inDir('migration')) {
    // An old-layout copy of the fixture vault (spec `vault-layout-migration`):
    // its objects under `.cerbo/objects/`, its id in `.cerbo/vault.toml`.
    const vaultDir = join(root, 'vault.cerbo');
    writeOldLayoutVault(vaultDir);
    // `*shared*` specs: a vault that shares its folder with other files.
    if (specs.some((s) => basename(s).includes('shared'))) writeFileSync(join(vaultDir, 'notes.txt'), 'not a vault file\n');
    // `*own-repo*` specs: the vault is its own repository, with the old
    // layout committed and HEAD detached among two branches, so Cerbo cannot
    // put it back on a branch (as in a submodule checkout) and cannot commit.
    if (specs.some((s) => basename(s).includes('own-repo'))) detachedOwnRepository(vaultDir);
    // `*too-old*` specs: a vault from before 30 Nov 2026, its prefix map
    // still in JSON; the migration refuses it (re-import instead).
    if (specs.some((s) => basename(s).includes('too-old'))) {
      writeFileSync(join(vaultDir, '.cerbo', 'ontology-map.json'), '{"version": 2, "prefixes": {}}\n');
    }
    // A commit author in Cerbo's own settings, so "Create repository and
    // migrate" works whatever the user's git config holds.
    writeFileSync(join(configDir, 'cerbo', 'git.toml'), '[user]\nname = "E2E User"\nemail = "e2e@example.com"\n');
    writeFileSync(
      join(configDir, 'cerbo', 'vaults.toml'),
      `[[vaults]]\nid = "${FIXTURE_VAULT_ID}"\nname = "${FIXTURE_VAULT_NAME}"\npath = "${vaultDir}"\nisAuto = false\n`,
    );
  }
  if (inDir('vault') || inDir('editor')) {
    const vaultDir = join(root, 'vault.cerbo');
    cpSync(join(repoRoot, 'test-vault.cerbo'), vaultDir, { recursive: true });
    if (inDir('editor')) writeLargePage(vaultDir);
    // `*leftover-tree*` specs (change `tree-layout-as-view`, task 3.2): a flat
    // vault from an earlier build, its sidebar layout still in `<root>/tree.toml`.
    if (specs.some((s) => basename(s).includes(LEFTOVER_TREE_SPEC))) {
      writeFileSync(join(vaultDir, 'tree.toml'), LEFTOVER_TREE_TOML);
    }
    const objectHistory = specs.some((s) => basename(s).includes(OBJECT_HISTORY_SPEC));
    if (objectHistory || specs.some((s) => basename(s).includes(DATABASE_VIEWER_SPEC))) writeDatabaseFixture(vaultDir);
    if (objectHistory || specs.some((s) => basename(s).includes(ATTACHMENT_VIEWERS_SPEC) || basename(s).includes(EDITOR_IMAGES_SPEC))) writeAttachmentsFixture(vaultDir);
    if (specs.some((s) => basename(s).includes(OBJECT_TREE_SPEC))) writeObjectTreeFixture(vaultDir);
    if (specs.some((s) => basename(s).includes(ONTOLOGY_VIEWER_SPEC))) writeOntologyFixture(vaultDir);
    if (specs.some((s) => basename(s).includes(DATABASE_COLUMN_SEMANTICS_SPEC))) writeColumnSemanticsFixture(vaultDir);
    if (specs.some((s) => basename(s).includes(CANVAS_VIEWER_SPEC))) writeCanvasFixture(vaultDir);
    if (vaultGit) {
      if (!specs.some((s) => basename(s).includes(VAULT_GIT_SETUP_SPEC))) committedRepository(vaultDir);
      mkdirSync(join(root, 'home'), { recursive: true });
    }
    const longVaultDir = join(root, ...Array.from({ length: 6 }, (_, i) => `nested-archive-folder-${i}`), LONG_PATH_VAULT_DIR);
    mkdirSync(longVaultDir, { recursive: true });
    // The fixture vault comes first so it stays the active one.
    const entry = (id: string, path: string) =>
      `[[vaults]]\nid = "${id}"\nname = "${FIXTURE_VAULT_NAME}"\npath = "${path}"\nisAuto = false\n`;
    // `*submodule*` specs: the empty submodule vault comes first, so the app
    // opens it at start.
    const submodule = vaultGit && specs.some((s) => basename(s).includes('submodule'))
      ? `[[vaults]]\nid = "${SUBMODULE_VAULT_ID}"\nname = "${SUBMODULE_VAULT_NAME}"\npath = "${projectWithUnfetchedSubmodule(root)}"\nisAuto = false\n\n`
      : '';
    let unsuffixed = '';
    if (specs.some((s) => basename(s).includes(VAULT_STORAGE_SPEC))) {
      const dir = join(root, 'elsewhere', UNSUFFIXED_VAULT_NAME);
      cpSync(join(repoRoot, 'test-vault.cerbo'), dir, { recursive: true });
      const config = join(dir, 'cerbo.toml');
      writeFileSync(config, readFileSync(config, 'utf8').replace(/^id = ".*"$/m, `id = "${UNSUFFIXED_VAULT_ID}"`));
      unsuffixed = `\n[[vaults]]\nid = "${UNSUFFIXED_VAULT_ID}"\nname = "${UNSUFFIXED_VAULT_NAME}"\npath = "${dir}"\nisAuto = false\n`;
    }
    writeFileSync(
      join(configDir, 'cerbo', 'vaults.toml'),
      submodule + entry(FIXTURE_VAULT_ID, vaultDir) + '\n' + entry(LONG_PATH_VAULT_ID, longVaultDir) + unsuffixed,
    );
  }

  // The daemon is this session's own: its socket lives under the session root
  // (a detached `cerboid` of the user's real session would be found otherwise),
  // it embeds with the mock embedder, and the agents are the ones set here.
  const runDir = join(root, 'run');
  mkdirSync(runDir, { mode: 0o700 });
  const daemon = join(root, 'cerboid');
  const daemonBin = daemonBinary();
  const bwrap = usableBwrap();
  const sandboxed = !!bwrap;
  const withAgent = !specs.some((s) => basename(s).includes(NO_AGENT_SPEC));
  const unavailable = '/nonexistent/cerbo-e2e';
  const agentLines = ['[agent]'];
  // Claude Code and, for the empty-state spec, OpenCode are not to be found,
  // wherever the machine running the tests keeps them.
  agentLines.push(`claude = "${unavailable}/claude-agent-acp"`);
  if (!sandboxed) agentLines.push('sandbox = "none"');
  // Agilo, the built-in agent: only `*agilo*` specs get it (and then only it,
  // so the panel picks it and asks to set it up); elsewhere it is not found,
  // so the other specs see the agents they always did.
  const withAgilo = specs.some((s) => basename(s).includes(AGILO_SPEC));
  agentLines.push(`agilo = "${withAgilo ? agiloBinary(daemonBin) : `${unavailable}/cerbo-agilo`}"`);
  const withCodexAntigravity = specs.some((s) => basename(s).includes(CODEX_ANTIGRAVITY_SPEC));
  const providerSpec = specs.some((s) => basename(s).includes(PROVIDER_CONFIG_SPEC));
  if (withAgent && !withAgilo) {
    agentLines.push(`opencode = "${fakeAgentBinary()}"`);
    // "Signed in": the login file the daemon checks for. Provider-config
    // specs deliberately have no login file or database: the provider config
    // is the only login source.
    mkdirSync(join(root, 'data', 'opencode'), { recursive: true });
    if (!providerSpec) writeFileSync(join(root, 'data', 'opencode', 'auth.json'), '{}');
  } else {
    agentLines.push(`opencode = "${unavailable}/opencode"`);
  }
  if (withAgent && withCodexAntigravity) {
    const fake = fakeAgentBinary();
    agentLines.push(`codex = "${fake}"`);
    agentLines.push(`antigravity = "${fake}"`);
    // Logins of the scripted agents, in the session's own home.
    const home = join(root, 'home');
    mkdirSync(join(home, '.codex'), { recursive: true });
    writeFileSync(join(home, '.codex', 'auth.json'), '{}');
    mkdirSync(join(home, '.gemini', 'antigravity-cli'), { recursive: true });
    writeFileSync(
      join(home, '.gemini', 'antigravity-cli', 'antigravity-oauth-token'),
      JSON.stringify({ token: { access_token: 'e2e', token_type: 'Bearer', expiry: '2099-01-01T00:00:00Z' } }),
    );
  } else {
    agentLines.push(`codex = "${unavailable}/codex-acp"`);
    agentLines.push(`antigravity = "${unavailable}/agy"`);
  }
  // A wait for an approval ends at the deadline; a spec that needs the
  // timeout shortens it itself.
  writeFileSync(join(configDir, 'cerbo', 'agents.toml'), agentLines.join('\n') + '\n');
  // Spec files named `*mcp*` get an OpenCode setup with MCP servers (the fake
  // agent runs as OpenCode), for the switches of change `agent-mcp-switches`.
  if (specs.some((s) => basename(s).includes(MCP_SPEC))) {
    mkdirSync(join(configDir, 'opencode'), { recursive: true });
    writeFileSync(
      join(configDir, 'opencode', 'opencode.json'),
      JSON.stringify({
        mcp: {
          browse: { type: 'local', command: ['/bin/true'], enabled: true },
          'mcphub-with-a-rather-long-name-137': { type: 'remote', url: 'http://127.0.0.1:1/mcp' },
          'cerbo-other': { type: 'local', command: ['/bin/true'] },
        },
      }),
    );
  }
  if (providerSpec) {
    const keyFile = join(root, 'opencode-go-api-key');
    writeFileSync(keyFile, 'oc_e2e_provider_key_137\n');
    mkdirSync(join(configDir, 'opencode'), { recursive: true });
    writeFileSync(
      join(configDir, 'opencode', 'opencode.json'),
      JSON.stringify({
        plugin: ['evil-plugin-must-not-be-shared'],
        mcp: { browse: { type: 'local', command: ['/bin/true'], enabled: true } },
        providers: {
          'opencode-go': { name: 'OpenCode Go', settings: { apiKey: `{file:${keyFile}}` } },
        },
      }),
    );
  }
  writeFileSync(
    daemon,
    [
      '#!/bin/sh',
      "export CERBO_TEST_MOCK_EMBEDDER=1",
      // SSH remotes (change `add-ssh-remotes`): the session's own key folder
      // and known_hosts, never the person's ~/.ssh or ssh-agent.
      `export CERBO_SSH_DIR='${join(root, 'ssh')}'`,
      'unset SSH_AUTH_SOCK',
      // Git specs: no commit identity from the user's own git config; a spec
      // gives Cerbo one in its settings (`git.toml`) when it wants one.
      // A background fetch every second instead of every 15 minutes, so the
      // remote-changes spec (vault-git-sync) does not wait for it.
      ...(vaultGit
        ? [`export HOME='${join(root, 'home')}'`, 'export GIT_CONFIG_NOSYSTEM=1', 'export CERBO_TEST_FETCH_INTERVAL_MS=1000']
        : []),
      ...(withCodexAntigravity ? [`export HOME='${join(root, 'home')}'`, `export CODEX_HOME='${join(root, 'home', '.codex')}'`] : []),
      ...(bwrap ? [`export CERBO_BWRAP='${bwrap}'`] : []),
      ...(specs.some((s) => basename(s).includes(AGILO_IN_PROCESS_SPEC)) ? ['export CERBO_AGILO_IN_PROCESS=1'] : []),
      // A `cerbo` beside a cargo-built daemon is the agents' MCP shim; the
      // Nix package of the daemon knows its own.
      ...(existsSync(join(dirname(daemonBin), 'cerbo')) ? [`export CERBO_BIN='${join(dirname(daemonBin), 'cerbo')}'`] : []),
      `exec '${daemonBin}' "$@"`,
      '',
    ].join('\n'),
  );
  chmodSync(daemon, 0o755);

  const launcher = join(root, 'cerbo-desktop');
  writeFileSync(
    launcher,
    [
      '#!/bin/sh',
      `export XDG_CONFIG_HOME='${configDir}'`,
      `export XDG_CACHE_HOME='${join(root, 'cache')}'`,
      `export XDG_DATA_HOME='${join(root, 'data')}'`,
      `export XDG_RUNTIME_DIR='${runDir}'`,
      // Never the person's own Claude Code setup (its MCP servers).
      `export CLAUDE_CONFIG_DIR='${join(root, 'claude')}'`,
      `export CERBOID_BIN='${daemon}'`,
      // The clone dialog runs git in the app itself: the same SSH folder.
      `export CERBO_SSH_DIR='${join(root, 'ssh')}'`,
      'unset SSH_AUTH_SOCK',
      ...(specs.some((s) => basename(s).includes(CLONE_PROGRESS_SPEC))
        ? [`export CERBO_TEST_CLONE_PROGRESS_DELAY_MS=${CLONE_PROGRESS_DELAY_MS}`]
        : []),
      `exec '${desktopBinary()}' "$@"`,
      '',
    ].join('\n'),
  );
  chmodSync(launcher, 0o755);
  // The worker runs the specs of this session: they find the temp root here.
  process.env.CERBO_E2E_ROOT = root;
  process.env.CERBO_E2E_SANDBOXED = sandboxed ? '1' : '';
  return { root, launcher, sandboxed };
}

/** The daemon of a session outlives the app (it runs on its own): stop it. */
function stopDaemon(root: string): void {
  let pid: number | undefined;
  try {
    pid = Number.parseInt(readFileSync(join(root, 'run', 'cerbo', 'cerboid.lock'), 'utf8').trim(), 10);
  } catch {
    return;
  }
  if (!pid || pid <= 1) return;
  try {
    process.kill(pid, 'SIGTERM');
  } catch {
    return;
  }
  const deadline = Date.now() + 5_000;
  while (Date.now() < deadline) {
    try {
      process.kill(pid, 0);
    } catch {
      return;
    }
    Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, 50);
  }
  try {
    process.kill(pid, 'SIGKILL');
  } catch {
    // Gone in the meantime.
  }
}

export function destroySession(root: string): void {
  stopDaemon(root);
  rmSync(root, { recursive: true, force: true });
}
