import {spawnSync} from 'node:child_process';
import {
  chmodSync,
  cpSync,
  mkdirSync,
  mkdtempSync,
  realpathSync,
  rmSync,
  writeFileSync,
} from 'node:fs';
import {tmpdir} from 'node:os';
import path from 'node:path';

/** The repository's scripts */
const SCRIPTS_FOLDER = path.resolve(import.meta.dirname, '..');

/**
 * A temporary Git repository with a copy of the scripts, which run with fakes of the commands they
 * call.
 */
export class ScriptSandbox {
  /** The repository's folder */
  folder = realpathSync(mkdtempSync(path.join(tmpdir(), 'watch-club-scripts-')));
  /** The folder of the fake commands, out of Git's sight */
  commandsFolder = path.join(this.folder, '.git/fake-commands');

  constructor() {
    spawnSync('git', ['init', '--quiet'], {cwd: this.folder});
    cpSync(SCRIPTS_FOLDER, path.join(this.folder, 'scripts'), {recursive: true});
    mkdirSync(this.commandsFolder);
  }

  /** Fakes a command with a shell script. */
  fakeCommand(name, script) {
    const file = path.join(this.commandsFolder, name);
    writeFileSync(file, `#!/bin/sh\n${script}\n`);
    chmodSync(file, 0o755);
  }

  /** Runs a command in the repository, with only these variables, and returns its status and output. */
  run(command, args, variables = {}) {
    return spawnSync(command, args, {
      cwd: this.folder,
      // biome-ignore lint/style/useNamingConvention: the name of an environment variable
      env: {PATH: `${this.commandsFolder}:/usr/bin:/bin`, ...variables},
      encoding: 'utf8',
    });
  }

  remove() {
    rmSync(this.folder, {recursive: true});
  }
}
