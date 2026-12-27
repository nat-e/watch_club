/**
 * Vite's part in casting: the TV's code, and a TV to cast to without a device.
 */
import {readFile} from 'node:fs/promises';
import {fileURLToPath} from 'node:url';
import {build, type Plugin, type Rolldown} from 'vite';

/** The path that WatchClub's receiver page loads the TV's code from, on every Instance */
const TV_CODE_PATH = 'assets/js/tv.js';

/** The folder of the emulated TV's page and scripts, on the dev server */
const EMULATOR_PATH = '/dev/cast/';

/** The scripts of the emulator, which `src/components/playback-sessions/cast-sender.ts` and the page load */
const EMULATOR_SCRIPTS = [
  'presentation-polyfill.js',
  'cast-sender-emulator.js',
  'cast-receiver-emulator.js',
];

/**
 * Serves the TV's code, `src/tv`, and adds it to the build: one classic script, apart from the web
 * app's modules, as the receiver page loads it.
 */
export function tvCode(): Plugin {
  return {
    name: 'tv-code',
    configureServer(server) {
      server.middlewares.use(`/${TV_CODE_PATH}`, (_request, response, next) => {
        bundleTvCode(server.config.root).then(code => {
          response.setHeader('Content-Type', 'text/javascript');
          response.setHeader('Cache-Control', 'no-cache');
          response.end(code);
        }, next);
      });
    },
    async generateBundle(this: Rolldown.PluginContext) {
      const root = this.environment.config.root;
      this.emitFile({type: 'asset', fileName: TV_CODE_PATH, source: await bundleTvCode(root)});
    },
  };
}

/**
 * Returns the TV's code in one script, which defines `WatchClubTv`. Its syntax is Chrome 74's, for
 * the old browsers of Chromecasts. `tsconfig.tv.json` checks that it only uses what they have.
 */
async function bundleTvCode(root: string): Promise<string> {
  const bundle = await build({
    configFile: false,
    root,
    logLevel: 'warn',
    resolve: {tsconfigPaths: true},
    // The web app's own files
    publicDir: false,
    build: {
      write: false,
      target: 'chrome74',
      lib: {entry: 'src/tv/tv.ts', formats: ['iife'], name: 'WatchClubTv', fileName: 'tv'},
      rolldownOptions: {
        // The API's client comes with TanStack Query, whose directives warn before it's left out
        onLog: (level, log, handleLog) => {
          if (log.code !== 'MODULE_LEVEL_DIRECTIVE') {
            handleLog(level, log);
          }
        },
      },
    },
  });
  const [output] = Array.isArray(bundle) ? bundle : [];
  const [script] = output?.output ?? [];
  if (script?.type !== 'chunk') {
    throw new Error("the TV's code didn't build into a script");
  }
  return script.code;
}

/**
 * Serves a TV that opens in a window, on the dev server only: WatchClub's receiver page with the
 * scripts of `@mattiasbuelens/chromecast-emulator`, which stand for Google Cast.
 */
export function castEmulator(): Plugin {
  return {
    name: 'cast-emulator',
    apply: 'serve',
    configureServer(server) {
      server.middlewares.use(`${EMULATOR_PATH}receiver`, (_request, response, next) => {
        emulatedReceiverPage().then(page => {
          response.setHeader('Content-Type', 'text/html');
          response.end(page);
        }, next);
      });
      for (const script of EMULATOR_SCRIPTS) {
        server.middlewares.use(`${EMULATOR_PATH}${script}`, (_request, response, next) => {
          const path = import.meta.resolve(`@mattiasbuelens/chromecast-emulator/${script}`);
          readFile(fileURLToPath(path)).then(content => {
            response.setHeader('Content-Type', 'text/javascript');
            response.end(content);
          }, next);
        });
      }
    },
  };
}

/** Returns the receiver page, with the emulator's scripts before Google's framework. */
async function emulatedReceiverPage(): Promise<string> {
  const page = await readFile(
    new URL('../../../cast_receiver/index.html', import.meta.url),
    'utf8',
  );
  const scripts = ['presentation-polyfill.js', 'cast-receiver-emulator.js']
    .map(script => `<script src="${EMULATOR_PATH}${script}"></script>`)
    .join('');
  return page.replace('<!-- cast emulator -->', scripts);
}
