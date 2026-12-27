import assert from 'node:assert/strict';
import {existsSync, mkdirSync, readFileSync, statSync, writeFileSync} from 'node:fs';
import path from 'node:path';
import {afterEach, beforeEach, describe, it} from 'node:test';
import {ScriptSandbox} from './support.mjs';

/** The Git LFS ID of the catalog's only clip */
const CLIP_ID = 'abcd1234';

let sandbox;
let media;

beforeEach(() => {
  sandbox = new ScriptSandbox();
  media = path.join(sandbox.folder, 'tmp/catalog');
  const objects = path.join(sandbox.folder, '.git/lfs/objects/ab/cd');
  mkdirSync(objects, {recursive: true});
  writeFileSync(path.join(objects, CLIP_ID), 'clip');
  sandbox.fakeCommand(
    'git-lfs',
    `if [ "$1" = ls-files ]; then echo '${CLIP_ID} - dev/catalog/media/movies/Example Movie (2001).mkv'; fi`,
  );
  sandbox.fakeCommand('docker', 'echo "docker was called" >&2; exit 1');
});

afterEach(() => {
  sandbox.remove();
});

describe('pnpm catalog, when something else runs the apps', () => {
  it('restores the clips once, without Docker', () => {
    // biome-ignore lint/style/useNamingConvention: the name of an environment variable
    const first = sandbox.run('scripts/catalog.sh', [], {DEV_SERVICES: 'external'});
    writeFileSync(path.join(media, 'added.mkv'), '');
    // biome-ignore lint/style/useNamingConvention: the name of an environment variable
    const second = sandbox.run('scripts/catalog.sh', [], {SOFA_WORKSPACE: '1'});

    assert.equal(first.status, 0, first.stderr);
    assert.equal(second.status, 0, second.stderr);
    assert.equal(readFileSync(path.join(media, 'movies/Example Movie (2001).mkv'), 'utf8'), 'clip');
    assert.ok(existsSync(path.join(media, 'added.mkv')));
  });

  it('resets the clips in the same folder, which containers mount', () => {
    // biome-ignore lint/style/useNamingConvention: the name of an environment variable
    sandbox.run('scripts/catalog.sh', [], {DEV_SERVICES: 'external'});
    const folderId = statSync(media).ino;
    writeFileSync(path.join(media, 'added.mkv'), '');

    const {status, stderr} = sandbox.run('scripts/catalog.sh', ['--reset'], {
      // biome-ignore lint/style/useNamingConvention: the name of an environment variable
      DEV_SERVICES: 'external',
    });

    assert.equal(status, 0, stderr);
    assert.equal(statSync(media).ino, folderId);
    assert.ok(existsSync(path.join(media, 'movies/Example Movie (2001).mkv')));
    assert.ok(!existsSync(path.join(media, 'added.mkv')));
  });
});
