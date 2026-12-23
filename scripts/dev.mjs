// Turns this worktree's dev components on and off, and waits until they're ready. The components are
// the long-running processes of process-compose.yaml. See docs/dev.md.
// Usage: pnpm dev [on|off <component>...]
import {execFileSync, spawnSync} from 'node:child_process';
import {readFileSync} from 'node:fs';
import {setTimeout as sleep} from 'node:timers/promises';
import {parseEnv} from 'node:util';

// Read from the file, as Turborepo doesn't pass them all to the mobile build, which runs this script
const settings = parseEnv(readFileSync('.env', 'utf8'));

/** The components' URLs, by name */
const COMPONENTS = {
  server: `http://localhost:${settings.PORT}`,
  web: settings.APP_URL,
  expo: `http://localhost:${settings.RCT_METRO_PORT}`,
  c4: `http://localhost:${settings.C4_PORT}`,
  'e2e-server': `http://localhost:${settings.E2E_PORT}`,
  'e2e-web': `http://localhost:${settings.E2E_WEB_PORT}`,
  'e2e-expo': `http://localhost:${settings.E2E_METRO_PORT}`,
};

/** process-compose's statuses of what doesn't run: one stopped before it ran stays `Terminating` */
const OFF_STATUSES = ['Disabled', 'Completed', 'Skipped', 'Terminating'];

const [action, ...names] =
  process.argv.length > 2 ? process.argv.slice(2) : ['on', 'server', 'web'];
const isValid = names.length > 0 && names.every(name => Object.hasOwn(COMPONENTS, name));

if (action === 'on' && isValid) {
  await turnOn(names);
} else if (action === 'off' && isValid) {
  await turnOff(names);
} else {
  exitWithError(
    `Usage: pnpm dev [on|off <component>...]\nComponents: ${Object.keys(COMPONENTS).join(', ')}`,
  );
}
printStates();

/** Starts the components unless they run, and waits until they're ready. */
async function turnOn(names) {
  execFileSync('pnpm', ['--silent', 'dev:start'], {stdio: 'inherit'});

  const states = readStates();
  for (const name of names.filter(name => states[name] === 'off')) {
    processCompose('process', 'start', name);
  }

  for (const name of names) {
    await waitUntilReady(name);
  }
}

/** Waits until the component is ready, or exits when it stopped. */
async function waitUntilReady(name) {
  let state = readStates()[name];
  while (state !== 'on') {
    const wasOff = state === 'off';
    await sleep(1000);
    state = readStates()[name];

    // Off twice in a row, as a code change also stops the server, but only for an instant
    if (wasOff && state === 'off') {
      exitWithError(`${name} stopped: see process-compose process logs ${name}`);
    }
  }
}

/** Stops the components, and waits until they no longer run. */
async function turnOff(names) {
  for (const name of names) {
    // process-compose returns before it stopped, and fails once there's nothing left to stop
    while (processCompose('process', 'stop', name).status === 0) {
      await sleep(200);
    }
  }
}

/** Returns whether each component is `on`, `starting` or `off`: all are when process-compose is. */
function readStates() {
  const {status, stdout} = processCompose('process', 'list', '--output', 'json');
  const processes = status === 0 ? JSON.parse(stdout) : [];

  const states = Object.fromEntries(Object.keys(COMPONENTS).map(name => [name, 'off']));
  for (const {name, status, is_ready: readiness} of processes) {
    if (Object.hasOwn(COMPONENTS, name) && !OFF_STATUSES.includes(status)) {
      states[name] = readiness === 'Ready' ? 'on' : 'starting';
    }
  }
  return states;
}

/** Prints each component's state, with its URL or how to turn it on. */
function printStates() {
  for (const [name, state] of Object.entries(readStates())) {
    if (state === 'off' && name.startsWith('e2e-')) {
      continue;
    }
    const hint = state === 'off' ? `pnpm dev on ${name}` : COMPONENTS[name];
    console.log(`${name.padEnd(10)}  ${state.padEnd(8)}  ${hint}`);
  }
}

/** Runs a process-compose command, and returns its exit status and output. */
function processCompose(...args) {
  return spawnSync('process-compose', args, {encoding: 'utf8'});
}

function exitWithError(message) {
  console.error(message);
  process.exit(1);
}
