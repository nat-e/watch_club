import assert from 'node:assert/strict';
import {writeFileSync} from 'node:fs';
import path from 'node:path';
import {afterEach, beforeEach, describe, it} from 'node:test';
import {ScriptSandbox} from './support.mjs';

/** The components that the fake process-compose lists, which all run */
const PROCESSES = ['server', 'web', 'expo', 'c4'].map(name => ({
  name,
  status: 'Running',
  // biome-ignore lint/style/useNamingConvention: the name of process-compose's field
  is_ready: 'Ready',
}));

let sandbox;

beforeEach(() => {
  sandbox = new ScriptSandbox();
  writeFileSync(
    path.join(sandbox.folder, '.env'),
    'PORT=4100\nWEB_PORT=4101\nAPP_URL=http://localhost:4101\nRCT_METRO_PORT=4102\nC4_PORT=4106\n',
  );
  sandbox.fakeCommand('pnpm', '');
  sandbox.fakeCommand('process-compose', `echo '${JSON.stringify(PROCESSES)}'`);
});

afterEach(() => {
  sandbox.remove();
});

/** Runs `pnpm dev` with these variables, and returns the URLs it prints, by component. */
function printedUrls(variables) {
  const {stdout, stderr, status} = sandbox.run(process.execPath, ['scripts/dev.mjs'], variables);
  assert.equal(status, 0, stderr);
  const rows = stdout
    .trim()
    .split('\n')
    .map(line => line.split(/\s+/));
  return Object.fromEntries(rows.map(([name, _state, url]) => [name, url]));
}

describe('pnpm dev', () => {
  it("prints the worktree's URLs", () => {
    const urls = printedUrls({});

    assert.equal(urls.web, 'http://localhost:4101');
    assert.equal(urls.expo, 'http://localhost:4102');
  });

  it("prints the URLs of a workspace's previews instead", () => {
    const urls = printedUrls({
      // biome-ignore-start lint/style/useNamingConvention: the names of environment variables
      SOFA_PREVIEW_URL_WEB: 'https://web-testtoken.preview.example',
      SOFA_PREVIEW_URL_EXPO: 'https://expo-testtoken.preview.example',
      // biome-ignore-end lint/style/useNamingConvention: the names of environment variables
    });

    assert.equal(urls.web, 'https://web-testtoken.preview.example');
    assert.equal(urls.expo, 'https://expo-testtoken.preview.example');
    assert.equal(urls.server, 'http://localhost:4100');
  });
});
