import tailwindcss from '@tailwindcss/vite';
import {tanstackRouter} from '@tanstack/router-plugin/vite';
import react from '@vitejs/plugin-react';
import {type DevEnvironment, defineConfig, type HotUpdateOptions, type Plugin} from 'vite';
import {castEmulator, tvCode} from './vite-plugins/tv.ts';

const WEB_PORT = Number(process.env.WEB_PORT ?? 5173);
if (Number.isNaN(WEB_PORT)) {
  throw new Error(`WEB_PORT must be a number, not ${process.env.WEB_PORT}`);
}

// In a Sofa workspace, the browser reaches the dev server through a preview, at this URL when it has
// one
const PREVIEW_URL = process.env.SOFA_PREVIEW_URL_WEB;
const IS_REMOTE_PREVIEW = Boolean(process.env.SOFA_WORKSPACE) || Boolean(PREVIEW_URL);
const PREVIEW_HOSTS = PREVIEW_URL ? [parsePreviewHost(PREVIEW_URL)] : [];

export default defineConfig({
  // The router plugin must come before the React plugin
  plugins: [
    tanstackRouter({target: 'react', autoCodeSplitting: true}),
    react(),
    tailwindcss(),
    restyleChangedPrototypes(),
    tvCode(),
    castEmulator(),
  ],
  resolve: {tsconfigPaths: true},
  // Sentry finds them next to the scripts, and shows the source of its stack traces
  build: {sourcemap: true},
  server: {
    port: WEB_PORT,
    strictPort: true,
    // The preview's proxy connects from outside the workspace, so not to localhost
    host: IS_REMOTE_PREVIEW ? true : undefined,
    // Vite always allows localhost too. Any other host could be a site that points its name here, to
    // read what the dev server serves
    allowedHosts: PREVIEW_HOSTS,
    // Forwards API calls, and the socket of TVs, to the server that `pnpm dev` runs on PORT
    proxy: {'/api': {target: `http://127.0.0.1:${process.env.PORT}`, ws: true}},
  },
});

/** Returns the host of the preview's URL. Throws when it isn't an HTTP URL. */
function parsePreviewHost(url: string): string {
  const previewUrl = new URL(url);
  // `web.example:443` parses too, as a URL with the scheme `web.example` and no host
  if (previewUrl.protocol !== 'http:' && previewUrl.protocol !== 'https:') {
    throw new Error(`SOFA_PREVIEW_URL_WEB must be an HTTP URL, not ${url}`);
  }
  return previewUrl.hostname;
}

/**
 * Rebuilds `src/index.css`, which sources the prototypes, when a prototype's file is created or
 * changed, so its classes apply.
 *
 * Tailwind's plugin (4.3.5) makes the CSS depend only on the files it found when it last built it:
 * it passes the folders of `@source` to Vite as globs, which Vite takes for file paths. Without
 * this, a new prototype's files, and their later changes, leave the CSS as it was until another
 * file changes. A new file elsewhere comes with a change to a file that imports it.
 */
function restyleChangedPrototypes(): Plugin {
  return {
    name: 'restyle-changed-prototypes',
    apply: 'serve',
    hotUpdate(this: {environment: DevEnvironment}, {type, file, modules}: HotUpdateOptions) {
      const {root} = this.environment.config;
      if (type === 'delete' || !file.startsWith(`${root}/prototypes/`)) {
        return;
      }

      const styles = this.environment.moduleGraph.getModulesByFile(`${root}/src/index.css`);
      return [...new Set([...modules, ...(styles ?? [])])];
    },
  };
}
