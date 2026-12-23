import {MutationObserver, onlineManager} from '@tanstack/react-query';
import {client, type Version} from '@watchclub/api';
import {afterEach, describe, expect, it, vi} from 'vitest';
import {askVersionsMutation, versionDetails, versionsQuery} from '../../src/playback/versions';
import {createQueryClient} from '../../src/query-client';

client.setConfig({baseUrl: 'https://watchclub.example.com'});

// biome-ignore-start lint/style/useNamingConvention: the API's fields are snake_case
const IN_4K: Version = {
  media_file_id: 'in-4k',
  file_name: 'The Paper Comet (2001) - 2160p.mkv',
  definition: '4k',
  is_hdr: true,
  size: 48_200_000_000,
  audio_languages: ['en', 'fr'],
};
const IN_SD: Version = {
  media_file_id: 'in-sd',
  file_name: 'The Paper Comet (2001).avi',
  definition: 'sd',
  is_hdr: false,
  size: 350_000_000,
  audio_languages: [],
};
// biome-ignore-end lint/style/useNamingConvention: the API's fields are snake_case

afterEach(() => {
  vi.unstubAllGlobals();
  onlineManager.setOnline(true);
});

describe('askVersionsMutation', () => {
  it('asks at each press, and hands the last answer to the pop-up', async () => {
    let versions = [IN_4K, IN_SD];
    const fetch = vi.fn(async (_request: Request) => Response.json(versions));
    vi.stubGlobal('fetch', fetch);
    const queryClient = createQueryClient();
    const press = () => new MutationObserver(queryClient, askVersionsMutation).mutate('media');

    await press();
    // The User played the other one meanwhile
    versions = [IN_SD, IN_4K];
    await press();
    const shown = await queryClient.fetchQuery(versionsQuery('media'));

    expect(shown).toEqual([IN_SD, IN_4K]);
    expect(fetch.mock.calls.map(([request]) => request.url)).toEqual([
      'https://watchclub.example.com/api/media/media/versions',
      'https://watchclub.example.com/api/media/media/versions',
    ]);
  });

  it('fails at once when the device is offline, without trying again', async () => {
    const fetch = vi.fn(() => Promise.reject(new TypeError('Failed to fetch')));
    vi.stubGlobal('fetch', fetch);
    onlineManager.setOnline(false);

    const pressed = new MutationObserver(createQueryClient(), askVersionsMutation).mutate('media');

    await expect(pressed).rejects.toThrow();
    expect(fetch).toHaveBeenCalledOnce();
  });
});

describe('versionDetails', () => {
  it("writes them in the app's language", () => {
    expect(versionDetails(IN_4K, 'en-US')).toEqual({
      name: '4K HDR',
      audioLanguages: 'English, French',
      size: '48.2 GB',
      fileName: 'The Paper Comet (2001) - 2160p.mkv',
    });
    const inFrench = versionDetails(IN_4K, 'fr-FR');
    expect(inFrench.audioLanguages).toBe('anglais, français');
    expect(inFrench.size).toMatch(/^48,2\sGo$/);
  });

  it('leaves out HDR and the languages that a file does not have', () => {
    expect(versionDetails(IN_SD, 'en-US')).toMatchObject({
      name: 'SD',
      audioLanguages: '',
      size: '350 MB',
    });
  });
});
