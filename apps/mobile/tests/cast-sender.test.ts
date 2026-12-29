import {client} from '@watchclub/api';
import {afterEach, beforeEach, describe, expect, it, vi} from 'vitest';
import {NATIVE_CAST_SENDER} from '@/components/playback-sessions/cast-sender';

const {googleCast, platform} = vi.hoisted(() => ({
  googleCast: {
    isAvailable: vi.fn<() => Promise<boolean>>(),
    connect: vi.fn<(castAppId: string) => Promise<string | null>>(),
    sendMessage: vi.fn<(namespace: string, message: string) => Promise<void>>(),
    endSession: vi.fn<() => Promise<void>>(),
  },
  // biome-ignore lint/style/useNamingConvention: React Native names it
  platform: {isTV: false},
}));

vi.mock('@/modules/google-cast', () => ({googleCast}));
// biome-ignore lint/style/useNamingConvention: React Native names it
vi.mock('react-native', () => ({Platform: platform}));

beforeEach(() => {
  vi.resetAllMocks();
  vi.stubGlobal('__DEV__', false);
  platform.isTV = false;
  client.setConfig({baseUrl: 'https://watchclub.example.com'});
  googleCast.isAvailable.mockResolvedValue(true);
});

afterEach(() => {
  vi.unstubAllGlobals();
});

describe('isAvailable', () => {
  it('follows the device, on an Instance that TVs can load', async () => {
    expect(await NATIVE_CAST_SENDER.isAvailable()).toBe(true);

    googleCast.isAvailable.mockResolvedValue(false);
    expect(await NATIVE_CAST_SENDER.isAvailable()).toBe(false);
  });

  it('is false without HTTPS, except in development', async () => {
    client.setConfig({baseUrl: 'http://192.168.1.10:4000'});
    expect(await NATIVE_CAST_SENDER.isAvailable()).toBe(false);

    vi.stubGlobal('__DEV__', true);
    expect(await NATIVE_CAST_SENDER.isAvailable()).toBe(true);
  });

  it('is false on a TV', async () => {
    platform.isTV = true;
    expect(await NATIVE_CAST_SENDER.isAvailable()).toBe(false);
  });
});

describe('connect', () => {
  it('opens the published Cast app in production, and the test one in development', async () => {
    googleCast.connect.mockResolvedValue('Living Room');

    await NATIVE_CAST_SENDER.connect();
    expect(googleCast.connect).toHaveBeenLastCalledWith('C95418C7');

    vi.stubGlobal('__DEV__', true);
    await NATIVE_CAST_SENDER.connect();
    expect(googleCast.connect).toHaveBeenLastCalledWith('8DEDC147');
  });

  it('sends the TV the token with the address of the Instance that gave it', async () => {
    googleCast.connect.mockResolvedValue('Living Room');

    const tv = await NATIVE_CAST_SENDER.connect();
    // The app signed in to another Instance since
    client.setConfig({baseUrl: 'https://other.example.com'});
    await tv?.sendCredentials({
      instanceUrl: 'https://watchclub.example.com',
      token: 'tv-token',
    });

    expect(tv?.tvName).toBe('Living Room');
    expect(googleCast.sendMessage).toHaveBeenCalledWith(
      'urn:x-cast:club.watch',
      '{"origin":"https://watchclub.example.com","token":"tv-token"}',
    );
    expect(googleCast.endSession).not.toHaveBeenCalled();
  });

  it('closes the receiver page once the User gives up', async () => {
    googleCast.connect.mockResolvedValue('Living Room');

    const tv = await NATIVE_CAST_SENDER.connect();
    tv?.end();

    expect(googleCast.endSession).toHaveBeenCalledOnce();
  });

  it('returns null when the User closes the list, and throws when the TV fails', async () => {
    googleCast.connect.mockResolvedValue(null);
    expect(await NATIVE_CAST_SENDER.connect()).toBeNull();

    googleCast.connect.mockRejectedValue(new Error('TIMEOUT'));
    await expect(NATIVE_CAST_SENDER.connect()).rejects.toThrow('TIMEOUT');
  });
});
