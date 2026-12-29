import {afterEach, describe, expect, it, vi} from 'vitest';
import {checkInstance, instanceUrl} from '@/instance-url';

/** The answer of an Instance that's set up. */
// biome-ignore lint/style/useNamingConvention: the API uses snake_case field names
const SET_UP = {name: 'Kflix', version: '1.0.0', needs_setup: false};

/** Answers `GET /api/instance` at the URL with the body, as the app at that address would. */
function serve(url: string, body: unknown) {
  vi.stubGlobal('fetch', (request: Request) =>
    request.url === `${url}/api/instance`
      ? Promise.resolve(Response.json(body))
      : Promise.reject(new TypeError('Failed to fetch')),
  );
}

afterEach(() => {
  vi.unstubAllGlobals();
});

describe('instanceUrl', () => {
  it('uses HTTPS unless the address says otherwise', () => {
    expect(instanceUrl(' watchclub.example.com ')).toBe('https://watchclub.example.com');
    expect(instanceUrl('HTTP://192.168.1.10:4000/')).toBe('http://192.168.1.10:4000');
  });

  it('gives an Instance the same URL however its address is written', () => {
    expect(instanceUrl('WatchClub.Example.com')).toBe('https://watchclub.example.com');
    expect(instanceUrl('https://watchclub.example.com:443')).toBe('https://watchclub.example.com');
    expect(instanceUrl('watchclub.example.com:4000')).toBe('https://watchclub.example.com:4000');
  });

  it('takes an IPv6 address', () => {
    expect(instanceUrl('http://[2001:DB8::1]:4000/')).toBe('http://[2001:db8::1]:4000');
  });

  it.each([
    ['a lookalike letter', 'https://\u0441lub.example.com', 'https://xn--lub-3ed.example.com'],
    ['an ideographic dot', 'https://evil\u3002example', 'https://evil.example'],
    ['a zero-width space', 'https://cl\u200Bub.example.com', 'https://club.example.com'],
    ['a decimal IP address', 'http://3232235786:4000', 'http://192.168.1.10:4000'],
    [
      'a right-to-left override',
      'https://example.com/\u202Emoc.bulc',
      'https://example.com/%E2%80%AEmoc.bulc',
    ],
  ])('shows where %s leads', (_disguise, address, url) => {
    expect(instanceUrl(address)).toBe(url);
  });

  it('keeps the path of an Instance behind a reverse proxy', () => {
    expect(instanceUrl('example.com/watchclub/')).toBe('https://example.com/watchclub');
  });

  it("rejects what isn't an address", () => {
    expect(instanceUrl('')).toBeNull();
    expect(instanceUrl('my watchclub')).toBeNull();
    expect(instanceUrl('ftp://example.com')).toBeNull();
    expect(instanceUrl('example.com?x=1')).toBeNull();
    expect(instanceUrl('example.com#x')).toBeNull();
    expect(instanceUrl('example.com:99999')).toBeNull();
  });

  it('rejects an address that leads to another host than the one it starts with', () => {
    for (const address of [
      'https://club.example.com@evil.example',
      'club.example.com:pw@evil.example',
      'club.example.com:443@evil.example/watchclub',
      'https://club.example.com%40evil.example',
      'https://club.example.com\\@evil.example',
    ]) {
      expect(instanceUrl(address), address).toBeNull();
    }
  });
});

describe('checkInstance', () => {
  it('accepts a WatchClub that is set up', async () => {
    serve('https://watchclub.example.com', SET_UP);
    expect(await checkInstance('watchclub.example.com')).toEqual({
      url: 'https://watchclub.example.com',
      name: 'Kflix',
    });
  });

  it("rejects what isn't an address", async () => {
    expect(await checkInstance('my watchclub')).toEqual({error: 'invalidAddress'});
  });

  it('rejects an address where no WatchClub answers', async () => {
    serve('https://watchclub.example.com', SET_UP);
    expect(await checkInstance('other.example.com')).toEqual({error: 'unreachable'});
    serve('https://other.example.com', {name: 'another app', version: '1.0.0'});
    expect(await checkInstance('other.example.com')).toEqual({error: 'unreachable'});
  });

  it("rejects a WatchClub that isn't set up yet", async () => {
    // biome-ignore lint/style/useNamingConvention: the API uses snake_case field names
    serve('https://watchclub.example.com', {...SET_UP, needs_setup: true});
    expect(await checkInstance('watchclub.example.com')).toEqual({error: 'needsSetup'});
  });
});
