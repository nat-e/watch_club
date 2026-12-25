import {get} from 'node:http';
import {fileURLToPath} from 'node:url';
import {createServer, loadConfigFromFile, type ServerOptions} from 'vite';
import {afterEach, beforeEach, describe, expect, it, vi} from 'vitest';

const CONFIG_FILE = fileURLToPath(new URL('../vite.config.ts', import.meta.url));

beforeEach(() => {
  // The tests can run in a workspace, which sets them
  vi.stubEnv('SOFA_WORKSPACE', '');
  vi.stubEnv('SOFA_PREVIEW_URL_WEB', '');
});

afterEach(() => {
  vi.unstubAllEnvs();
});

/** Returns the config's options for the dev server, with the variables of the environment. */
async function loadServerOptions(): Promise<ServerOptions> {
  const loaded = await loadConfigFromFile({command: 'serve', mode: 'development'}, CONFIG_FILE);
  return loaded?.config.server ?? {};
}

/** Returns whether a dev server with these options answers requests for the host. */
async function answersHost({allowedHosts}: ServerOptions, host: string): Promise<boolean> {
  // It serves nothing, so it answers 404 for the hosts it allows, and 403 for the others
  const server = await createServer({
    configFile: false,
    appType: 'custom',
    logLevel: 'silent',
    optimizeDeps: {noDiscovery: true},
    server: {host: '127.0.0.1', port: 0, ws: false, allowedHosts},
  });
  try {
    await server.listen();
    const url = server.resolvedUrls?.local[0] ?? '';
    const status = await new Promise<number | undefined>((resolve, reject) => {
      get(url, {headers: {host}}, response => {
        response.resume();
        resolve(response.statusCode);
      }).on('error', reject);
    });
    return status !== 403;
  } finally {
    await server.close();
  }
}

describe('the dev server', () => {
  it('only listens on localhost by default', async () => {
    const options = await loadServerOptions();

    expect(options.host).toBeUndefined();
    expect(options.allowedHosts).toEqual([]);
  });

  it('listens on every address in a workspace without a preview', async () => {
    vi.stubEnv('SOFA_WORKSPACE', 'workspace-1');

    const options = await loadServerOptions();

    expect(options.host).toBe(true);
    expect(options.allowedHosts).toEqual([]);
  });

  it("answers the preview's host and localhost, and no other", async () => {
    vi.stubEnv('SOFA_PREVIEW_URL_WEB', 'https://web-testtoken.preview.example/');

    const options = await loadServerOptions();

    expect(options.host).toBe(true);
    expect(await answersHost(options, 'web-testtoken.preview.example')).toBe(true);
    expect(await answersHost(options, 'localhost:4101')).toBe(true);
    expect(await answersHost(options, 'other.preview.example')).toBe(false);
    expect(await answersHost(options, 'evil.example')).toBe(false);
  });

  it("fails when the preview's URL is invalid", async () => {
    vi.stubEnv('SOFA_PREVIEW_URL_WEB', 'web-testtoken.preview.example');

    await expect(loadServerOptions()).rejects.toThrow('Invalid URL');
  });

  it("fails when the preview's URL has no scheme", async () => {
    vi.stubEnv('SOFA_PREVIEW_URL_WEB', 'web.example:443');

    await expect(loadServerOptions()).rejects.toThrow('SOFA_PREVIEW_URL_WEB must be an HTTP URL');
  });
});
