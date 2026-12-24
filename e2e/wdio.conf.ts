// WebdriverIO -> tauri-driver -> WebKitWebDriver -> cerbo-desktop.
// See openspec/changes/add-desktop-e2e-tests/design.md.
import { spawn, type ChildProcess } from 'node:child_process';
import { connect } from 'node:net';
import { SevereServiceError } from 'webdriverio';
import { createSession, desktopBinary, destroySession } from './session.ts';

let tauriDriver: ChildProcess | undefined;
let sessionRoot: string | undefined;

// This checkout's own WebDriver ports in the dev shell (scripts/dev-ports.sh),
// so that suites of several git worktrees run at the same time.
const driverPort = Number(process.env.CERBO_E2E_DRIVER_PORT ?? 4444);
const nativePort = Number(process.env.CERBO_E2E_NATIVE_PORT ?? 4445);

/** Whether something accepts connections on a local port. */
function listening(port: number): Promise<boolean> {
  return new Promise((done) => {
    const socket = connect({ host: '127.0.0.1', port });
    socket.once('connect', () => {
      socket.destroy();
      done(true);
    });
    socket.once('error', () => done(false));
  });
}

/** Wait until a local port accepts connections; false after `ms`. */
async function waitListening(port: number, ms: number): Promise<boolean> {
  const deadline = Date.now() + ms;
  while (Date.now() < deadline) {
    if (await listening(port)) return true;
    await new Promise((r) => setTimeout(r, 50));
  }
  return false;
}

export const config: WebdriverIO.Config = {
  runner: 'local',
  hostname: '127.0.0.1',
  port: driverPort,
  specs: ['./specs/**/*.e2e.ts'],
  // WebKitGTK allows one automation context at a time.
  maxInstances: 1,
  capabilities: [
    {
      // Replaced per session by the isolating launcher in beforeSession.
      // @ts-expect-error tauri-driver specific capability
      'tauri:options': { application: '' },
    },
  ],
  logLevel: 'warn',
  framework: 'mocha',
  reporters: ['spec'],
  mochaOpts: { ui: 'bdd', timeout: 60_000 },

  async onPrepare() {
    try {
      desktopBinary();
    } catch (e) {
      // Only a SevereServiceError stops WebdriverIO before workers start.
      throw new SevereServiceError((e as Error).message);
    }
    // A driver of another run on these ports would drive the wrong app.
    for (const port of [driverPort, nativePort]) {
      if (await listening(port)) {
        throw new SevereServiceError(
          `port ${port} is taken: another e2e run uses this checkout's WebDriver ports ` +
            '(CERBO_E2E_DRIVER_PORT, CERBO_E2E_NATIVE_PORT; scripts/dev-ports.sh)',
        );
      }
    }
    const nativeDriver = process.env.WEBKIT_WEBDRIVER ?? 'WebKitWebDriver';
    tauriDriver = spawn(
      'tauri-driver',
      ['--port', String(driverPort), '--native-port', String(nativePort), '--native-driver', nativeDriver],
      { stdio: [null, process.stdout, process.stderr] },
    );
    if (!(await waitListening(driverPort, 10_000))) {
      tauriDriver.kill();
      throw new SevereServiceError(`tauri-driver did not start on port ${driverPort}`);
    }
  },

  beforeSession(_config, capabilities, specs) {
    const session = createSession(specs);
    sessionRoot = session.root;
    // @ts-expect-error tauri-driver specific capability
    capabilities['tauri:options'] = { application: session.launcher };
  },

  afterSession() {
    if (sessionRoot) destroySession(sessionRoot);
  },

  onComplete() {
    tauriDriver?.kill();
  },
};
