#!/usr/bin/env node
// Screenshots of a running web app, logged in, at several widths.
//
//   shots.mjs --url <base url> [options] <page> [action...] [<page> [action...]]...
//
//   <page>      name=path            a page to capture, by the path after the base URL
//   action      click=<selector>     before the capture, in order, on the first match on screen;
//               hover=, focus=, and type=<selector>:text are the other actions
//   --widths    390,1440             comma-separated viewport widths (default)
//   --out       shots                folder for the images
//   --login     /sign-in             the login page. The script waits for its password field,
//                                    fills it and the form's first text field, then presses
//                                    Enter. The login succeeds once the password field is gone,
//                                    whether the app loads a new page or draws one in the browser
//   --user, --pass                   the credentials
//   --wait      .phx-connected       a selector to wait for before filling the login form
//   --state     <file>               save the login cookies here and reuse them next time
//   --height    900                  viewport height
//
// Prints one "shot: <file>" line per image, then "error: <page> <width>: <message>" for each
// browser console error or page error, and nothing else. Exits 1 when the login fails.
//
// Needs node and npm. The first run installs playwright-core and its headless Chromium in
// ${XDG_CACHE_HOME:-~/.cache}/prototype-shots.

import {execFileSync} from 'node:child_process';
import {existsSync, mkdirSync} from 'node:fs';
import {homedir} from 'node:os';
import path from 'node:path';
import {pathToFileURL} from 'node:url';

const PLAYWRIGHT_VERSION = '1.57.0';
const ACTIONS = new Set(['click', 'hover', 'focus', 'type']);

function parseArgs(argv) {
  const options = {widths: '390,1440', out: 'shots', height: '900'};
  const pages = [];
  for (let argumentIndex = 0; argumentIndex < argv.length; argumentIndex++) {
    const argument = argv[argumentIndex];
    if (argument.startsWith('--')) {
      // The option's value is the next argument
      argumentIndex++;
      options[argument.slice(2)] = argv[argumentIndex];
      continue;
    }
    const equalsIndex = argument.indexOf('=');
    if (equalsIndex === -1) {
      fail(`Expected name=path or action=selector, got "${argument}"`);
    }
    const key = argument.slice(0, equalsIndex);
    const value = argument.slice(equalsIndex + 1);
    if (ACTIONS.has(key)) {
      if (pages.length === 0) {
        fail(`Action "${argument}" comes before any page`);
      }
      pages.at(-1).actions.push({kind: key, value});
    } else {
      pages.push({name: key, path: value, actions: []});
    }
  }

  if (!options.url) {
    fail('--url is required');
  }
  if (pages.length === 0) {
    fail('No page given');
  }
  const widths = options.widths.split(',').map(width => parsePixels(width, '--widths'));
  const height = parsePixels(options.height, '--height');
  return {options, pages, widths, height};
}

/** Returns `text` as a number of pixels, or fails when it isn't a positive number. */
function parsePixels(text, option) {
  const pixels = Number(text);
  if (Number.isNaN(pixels) || pixels <= 0) {
    fail(`${option} takes a number of pixels, got "${text}"`);
  }
  return pixels;
}

function fail(message) {
  console.error(message);
  process.exit(1);
}

async function loadPlaywright() {
  const cache = path.join(
    // biome-ignore lint/suspicious/noUndeclaredEnvVars: the user's cache folder, which the shell sets
    process.env.XDG_CACHE_HOME || path.join(homedir(), '.cache'),
    'prototype-shots',
  );
  const playwrightPackagePath = path.join(cache, 'node_modules', 'playwright-core');
  if (!existsSync(path.join(playwrightPackagePath, 'package.json'))) {
    mkdirSync(cache, {recursive: true});
    execFileSync(
      'npm',
      [
        'install',
        '--prefix',
        cache,
        '--no-audit',
        '--no-fund',
        '--loglevel=error',
        `playwright-core@${PLAYWRIGHT_VERSION}`,
      ],
      {stdio: ['ignore', 'ignore', 'inherit']},
    );
  }
  const playwright = await import(pathToFileURL(path.join(playwrightPackagePath, 'index.js')).href);
  const chromium = playwright.chromium || playwright.default.chromium;
  if (!existsSync(chromium.executablePath())) {
    execFileSync(
      'node',
      [path.join(playwrightPackagePath, 'cli.js'), 'install', 'chromium-headless-shell'],
      {stdio: ['ignore', 'ignore', 'inherit']},
    );
  }
  return chromium;
}

/**
 * The browser context the pages open in, logged in when `--login` is given: with the cookies that
 * `--state` saved, or by filling the login form. When the saved cookies no longer work, it logs in
 * again in a new context, and opens the page again there.
 */
class Session {
  /** The browser context, once `start` opens it */
  context = null;

  constructor(browser, options, viewport) {
    this.browser = browser;
    this.options = options;
    this.contextOptions = {reducedMotion: 'reduce', viewport};
    if (options.state && existsSync(options.state)) {
      this.contextOptions.storageState = options.state;
    }
  }

  /** Opens the context, and logs in unless saved cookies do. */
  async start() {
    this.context = await this.browser.newContext(this.contextOptions);
    if (this.options.login && !this.contextOptions.storageState) {
      await login(this.context, this.options);
    }
  }

  /** Opens `url` in a new page at `viewport`'s size, logged in, and returns it as `openPage` does. */
  async open(url, viewport) {
    const opened = await openPage(this.context, url, viewport);
    const usesSavedLogin = this.options.login && this.contextOptions.storageState;
    if (!usesSavedLogin || !(await showsLoginForm(opened.page))) {
      return opened;
    }

    // The saved cookies no longer work: log in again without them, then open the page again. Only
    // once, as the new login can't have expired already
    await opened.page.close();
    await this.context.close();
    delete this.contextOptions.storageState;
    await this.start();
    return openPage(this.context, url, viewport);
  }
}

/**
 * Opens `url` in a new page of `context` at `viewport`'s size. Returns the page and its errors:
 * its console errors, its uncaught errors and its failure to load, which keep coming until it
 * closes.
 */
async function openPage(context, url, viewport) {
  const page = await context.newPage();
  await page.setViewportSize(viewport);
  const errors = [];
  page.on('console', message => {
    if (message.type() === 'error') {
      errors.push(message.text());
    }
  });
  page.on('pageerror', error => {
    errors.push(error.message);
  });
  await page.goto(url, {waitUntil: 'networkidle'}).catch(error => {
    errors.push(error.message);
  });
  return {page, errors};
}

/** Returns whether the page shows a login form, by its password field. */
async function showsLoginForm(page) {
  return (await page.locator('input[type=password]').count()) > 0;
}

async function login(context, options) {
  const page = await context.newPage();
  await page.goto(new URL(options.login, options.url).href, {waitUntil: 'networkidle'});
  if (options.wait) {
    await page.waitForSelector(options.wait, {timeout: 15000});
  }
  // A client-rendered app draws the form once its scripts run, so wait until it shows
  const password = page.locator('input[type=password]').first();
  const hasForm = await password.waitFor({state: 'visible', timeout: 15000}).then(
    () => true,
    () => false,
  );
  if (!hasForm) {
    fail(`Login failed at ${options.login}: no password field showed up`);
  }
  const form = page.locator('form', {has: password}).first();
  const username = form
    .locator(
      'input:not([type=password]):not([type=hidden]):not([type=checkbox]):not([type=submit])',
    )
    .first();
  await username.fill(options.user || '');
  await password.fill(options.pass || '');
  await password.press('Enter');
  // A client-rendered app may change the URL before it draws the next page, so success is the
  // password field going away, not a navigation
  const signedIn = await page
    .locator('input[type=password]')
    .first()
    .waitFor({state: 'hidden', timeout: 20000})
    .then(
      () => true,
      () => false,
    );
  await settle(page);
  await page.close();
  if (!signedIn) {
    fail(`Login failed at ${options.login}: the password field is still on the page`);
  }
  if (options.state) {
    await context.storageState({path: options.state});
  }
}

/** Waits until the page stops loading. */
async function settle(page) {
  try {
    await page.waitForLoadState('networkidle');
  } catch {
    // A page that keeps polling never goes idle: capture it as it is
  }
}

async function act(page, action) {
  if (action.kind === 'type') {
    const colon = action.value.indexOf(':');
    await firstShown(page, action.value.slice(0, colon)).fill(action.value.slice(colon + 1));
  } else {
    await firstShown(page, action.value)[action.kind]();
  }
  await settle(page);
  await page.waitForTimeout(300);
}

/**
 * Returns the first element on screen that `selector` matches: a page may draw a control in
 * several places and show only one, such as a bar's button that moves to another bar on phones.
 */
function firstShown(page, selector) {
  return page.locator(selector).filter({visible: true}).first();
}

async function main() {
  const {options, pages, widths, height} = parseArgs(process.argv.slice(2));
  const out = path.resolve(options.out);
  mkdirSync(out, {recursive: true});

  const chromium = await loadPlaywright();
  const browser = await chromium.launch();
  const session = new Session(browser, options, {width: widths[0], height});
  await session.start();

  const errors = [];
  for (const width of widths) {
    for (const spec of pages) {
      const url = new URL(spec.path, options.url).href;
      const {page, errors: pageErrors} = await session.open(url, {width, height});
      for (const action of spec.actions) {
        await act(page, action).catch(error => {
          pageErrors.push(`${action.kind}=${action.value}: ${error.message.split('\n')[0]}`);
        });
      }
      await page.waitForTimeout(300);
      const file = path.join(out, `${spec.name}-${width}.png`);
      await page.screenshot({path: file, fullPage: true});
      console.log(`shot: ${file}`);
      await page.close();
      errors.push(...pageErrors.map(error => `${spec.name} ${width}: ${error}`));
    }
  }
  await browser.close();
  for (const error of [...new Set(errors)].slice(0, 30)) {
    console.log(`error: ${error}`);
  }
}

main().catch(error => {
  fail(error.stack ?? error.message);
});
