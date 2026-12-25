import assert from 'node:assert/strict';
import {existsSync, readFileSync, writeFileSync} from 'node:fs';
import path from 'node:path';
import {afterEach, beforeEach, describe, it} from 'node:test';
import {parseEnv} from 'node:util';
import {ScriptSandbox} from './support.mjs';

let sandbox;
let settingsFile;
let socketFile;

beforeEach(() => {
  sandbox = new ScriptSandbox();
  settingsFile = path.join(sandbox.folder, '.env');
  socketFile = path.join(sandbox.folder, '.process-compose.sock');
  sandbox.fakeCommand('mise', '');
});

afterEach(() => {
  sandbox.remove();
});

/** Runs the setup with these variables, and returns its exit status and output. */
function setUp(variables) {
  return sandbox.run('scripts/workspace/setup.sh', [], variables);
}

describe('the setup of a workspace', () => {
  it('refuses to run outside a workspace', () => {
    const {status} = setUp({});

    assert.equal(status, 1);
    assert.ok(!existsSync(settingsFile));
  });

  it("keeps a developer's own settings", () => {
    writeFileSync(settingsFile, 'TMDB_API_TOKEN=token\n');

    // biome-ignore lint/style/useNamingConvention: the name of an environment variable
    const {status} = setUp({DEV_SERVICES: 'external'});

    assert.equal(status, 1);
    assert.equal(readFileSync(settingsFile, 'utf8'), 'TMDB_API_TOKEN=token\n');
  });

  it("keeps a developer's own settings that run the services outside Docker", () => {
    const ownSettings = 'DEV_SERVICES=external\nTMDB_API_TOKEN=token\n';
    writeFileSync(settingsFile, ownSettings);

    // biome-ignore lint/style/useNamingConvention: the name of an environment variable
    const {status} = setUp({DEV_SERVICES: 'external'});

    assert.equal(status, 1);
    assert.equal(readFileSync(settingsFile, 'utf8'), ownSettings);
  });

  it("writes the settings without the environment's secrets", () => {
    const {status, stderr} = setUp({
      // biome-ignore-start lint/style/useNamingConvention: the names of environment variables
      SOFA_WORKSPACE: '1',
      TMDB_API_TOKEN: 'token',
      HARDCOVER_API_TOKEN: 'token',
      ENCRYPTION_KEY: 'key',
      // biome-ignore-end lint/style/useNamingConvention: the names of environment variables
    });

    assert.equal(status, 0, stderr);
    const settings = parseEnv(readFileSync(settingsFile, 'utf8'));
    assert.equal(settings.DEV_SERVICES, 'external');
    assert.equal(settings.APP_URL, 'http://localhost:4101');
    for (const name of ['TMDB_API_TOKEN', 'HARDCOVER_API_TOKEN', 'ENCRYPTION_KEY']) {
      assert.ok(!Object.hasOwn(settings, name), name);
    }
  });

  it("follows the preview's URL when it runs again", () => {
    // biome-ignore lint/style/useNamingConvention: the name of an environment variable
    setUp({SOFA_WORKSPACE: '1'});

    const {status, stderr} = setUp({
      // biome-ignore-start lint/style/useNamingConvention: the names of environment variables
      SOFA_WORKSPACE: '1',
      SOFA_PREVIEW_URL_WEB: 'https://web-testtoken.preview.example',
      // biome-ignore-end lint/style/useNamingConvention: the names of environment variables
    });

    assert.equal(status, 0, stderr);
    const settings = parseEnv(readFileSync(settingsFile, 'utf8'));
    assert.equal(settings.APP_URL, 'https://web-testtoken.preview.example');
  });

  it('deletes the socket of a process-compose that is gone, and keeps a live one', () => {
    writeFileSync(socketFile, '');
    // biome-ignore lint/style/useNamingConvention: the name of an environment variable
    setUp({SOFA_WORKSPACE: '1'});
    assert.ok(existsSync(socketFile));

    sandbox.fakeCommand('mise', 'case "$*" in *"project state"*) exit 1 ;; esac');
    // biome-ignore lint/style/useNamingConvention: the name of an environment variable
    setUp({SOFA_WORKSPACE: '1'});
    assert.ok(!existsSync(socketFile));
  });
});
