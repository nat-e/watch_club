// Turns this worktree's dev components on and off, and waits until they're ready. The components are
// the long-running processes of process-compose.yaml. See docs/dev.md.
// Usage: pnpm dev [on|off <component>...]
import {execFileSync, spawnSync} from 'node:child_process';
import {readFileSync} from 'node:fs';
import {setTimeout as sleep} from 'node:timers/promises';
import {parseEnv} from 'node:util';

// Read from the file, as Turborepo doesn't pass them all to the mobile build, which runs this script
const settings = parseEnv(readFileSync('.env', 'utf8'));

/** The components' URLs, by name: in a Sofa workspace, those of its previews */
const COMPONENT_URLS = {
  server: `http://localhost:${settings.PORT}`,
  web: process.env.SOFA_PREVIEW_URL_WEB || settings.APP_URL,
  expo: process.env.SOFA_PREVIEW_URL_EXPO || `http://localhost:${settings.RCT_METRO_PORT}`,
  c4: `http://localhost:${settings.C4_PORT}`,
  'e2e-server': `http://localhost:${settings.E2E_PORT}`,
  'e2e-web': `http://localhost:${settings.E2E_WEB_PORT}`,
  'e2e-expo': `http://localhost:${settings.E2E_METRO_PORT}`,
};

/** process-compose's statuses of what stopped: one stopped before it ran stays `Terminating` */
const STOPPED_STATUSES = ['Completed', 'Skipped', 'Terminating'];

const [action, ...names] =
  process.argv.length > 2 ? process.argv.slice(2) : ['on', 'server', 'web'];
const isValidCommand =
  ['on', 'off'].includes(action) &&
  names.length > 0 &&
  names.every(name => Object.hasOwn(COMPONENT_URLS, name));

if (!isValidCommand) {
  exitWithError(
    `Usage: pnpm dev [on|off <component>...]\nComponents: ${Object.keys(COMPONENT_URLS).join(', ')}`,
  );
}
if (action === 'on') {
  await turnOn(names);
} else {
  await turnOff(names);
}
printStates();

/** Starts the components unless they run, and waits until they're ready. */
async function turnOn(names) {
  execFileSync('pnpm', ['--silent', 'dev:start'], {stdio: 'inherit'});

  const processes = readProcesses();
  for (const name of names.filter(name => componentState(processes[name]) === 'off')) {
    runProcessCompose('process', 'start', name);
  }

  for (const name of names) {
    await waitUntilReady(name);
  }
}

/** Waits until the component is ready, or exits when it stopped. */
async function waitUntilReady(name) {
  let component = readProcesses()[name];
  while (componentState(component) !== 'on') {
    const wasStopped = isStopped(component);
    await sleep(1000);
    component = readProcesses()[name];

    // Stopped twice in a row, as a code change also stops the server, but only for an instant
    if (wasStopped && isStopped(component)) {
      exitWithError(`${name} stopped: see process-compose process logs ${name}`);
    }
  }
}

/** Stops the components, and waits until they no longer run. */
async function turnOff(names) {
  for (const name of names) {
    // process-compose returns before it stopped, and fails once there's nothing left to stop
    while (runProcessCompose('process', 'stop', name).status === 0) {
      await sleep(200);
    }
  }
}

/** Returns process-compose's processes by name: none when it isn't running. */
function readProcesses() {
  const {status, stdout} = runProcessCompose('process', 'list', '--output', 'json');
  const processes = status === 0 ? JSON.parse(stdout) : [];
  return Object.fromEntries(processes.map(component => [component.name, component]));
}

/**
 * Returns whether a component is `on`, `starting` or `off`, from its process in `readProcesses`. Every
 * component is `off` when process-compose isn't running.
 */
function componentState(component) {
  if (isStopped(component) || component.status === 'Disabled') {
    return 'off';
  }
  return component.is_ready === 'Ready' ? 'on' : 'starting';
}

/**
 * Returns whether a component stopped, or process-compose did. A `Disabled` one didn't: once started,
 * it keeps this status while it waits for the processes it depends on.
 */
function isStopped(component) {
  return !component || STOPPED_STATUSES.includes(component.status);
}

/** Prints each component's state, with its URL or how to turn it on. */
function printStates() {
  const processes = readProcesses();
  for (const [name, url] of Object.entries(COMPONENT_URLS)) {
    const state = componentState(processes[name]);
    if (state === 'off' && name.startsWith('e2e-')) {
      continue;
    }
    const hint = state === 'off' ? `pnpm dev on ${name}` : url;
    console.log(`${name.padEnd(10)}  ${state.padEnd(8)}  ${hint}`);
  }
}

/** Runs a process-compose command, and returns its exit status and output. */
function runProcessCompose(...args) {
  return spawnSync('process-compose', args, {encoding: 'utf8'});
}

function exitWithError(message) {
  console.error(message);
  process.exit(1);
}
