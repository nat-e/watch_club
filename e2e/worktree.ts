/**
 * The worktree's settings for the end-to-end tests, from its `.env` and `mise.toml`, as mise gives
 * them to the tools it runs: the shell that runs the tests can hold older ones.
 */
import {execFile, execFileSync} from 'node:child_process';
import path from 'node:path';
import {promisify} from 'node:util';

/** The repository's root, which the scripts run from. */
const ROOT = path.resolve(import.meta.dirname, '..');

/** The environment of the worktree's tools, with the settings of its `.env` and `mise.toml`. */
const ENVIRONMENT: NodeJS.ProcessEnv = {
  ...process.env,
  ...JSON.parse(execFileSync('mise', ['env', '--json'], {cwd: ROOT, encoding: 'utf8'})),
};

/** The worktree's end-to-end test stack: where its apps run, and the devices they run on. */
export const WORKTREE = {
  /** The test stack's server, whose API tests use to arrange what they don't test */
  apiUrl: `http://localhost:${setting('E2E_PORT')}`,
  /** The test stack's web app */
  webUrl: `http://localhost:${setting('E2E_WEB_PORT')}`,
  /** The test stack's Expo dev server, which the mobile app loads from, as the device sees it */
  metroUrl: `http://localhost:${setting('E2E_METRO_PORT')}`,
  /** The name of the worktree's iOS Simulator and Android Emulator */
  device: setting('E2E_DEVICE'),
  /** The repository's root, where the primary worktree's development builds are */
  primaryRoot: path.dirname(
    execFileSync('git', ['rev-parse', '--path-format=absolute', '--git-common-dir'], {
      cwd: ROOT,
      encoding: 'utf8',
    }).trim(),
  ),
  root: ROOT,
};

/**
 * Runs the repository's script, such as `scripts/e2e/start.sh`, with the worktree's settings, and
 * throws with its output when it fails.
 */
export async function runScript(
  script: string,
  args: string[],
  signal?: AbortSignal,
): Promise<void> {
  try {
    await promisify(execFile)(path.join(ROOT, script), args, {
      cwd: ROOT,
      env: ENVIRONMENT,
      signal,
      maxBuffer: 10 * 1024 * 1024,
    });
  } catch (error) {
    // execFile's errors carry what the script printed
    const output =
      error instanceof Error && 'stdout' in error && 'stderr' in error
        ? `${String(error.stdout)}${String(error.stderr)}`
        : '';
    throw new Error(`${script} ${args.join(' ')} failed:\n${output}`, {cause: error});
  }
}

/** Runs the repository's script with the worktree's settings, and shows its warnings. */
export function runScriptSync(script: string, args: string[]): void {
  execFileSync(path.join(ROOT, script), args, {
    cwd: ROOT,
    env: ENVIRONMENT,
    stdio: ['ignore', 'ignore', 'inherit'],
  });
}

/** Returns the worktree's setting, or throws with the line to add to `.env` when it has none. */
function setting(name: string): string {
  const value = ENVIRONMENT[name];
  if (!value) {
    throw new Error(
      `Add ${name} to .env: .env.example shows it, and the setup of new worktrees sets it`,
    );
  }
  return value;
}
