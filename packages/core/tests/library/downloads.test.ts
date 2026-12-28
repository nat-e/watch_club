import {MutationObserver, onlineManager} from '@tanstack/react-query';
import {ApiError, client, type Download, type NextMedia} from '@watchclub/api';
import {afterEach, beforeEach, describe, expect, it, vi} from 'vitest';
import {createI18n} from '../../src/l10n';
import {
  askDownloadsMutation,
  downloadableMediaId,
  downloadFailureMessage,
  downloadOption,
  downloadsQuery,
} from '../../src/library/downloads';
import {createQueryClient} from '../../src/query-client';

// biome-ignore-start lint/style/useNamingConvention: the API's fields are snake_case
const PRELIMS: Download = {
  kind: 'video',
  media_file_id: 'prelims',
  parts: [
    {number: 1, name: 'Prelims'},
    {number: 2, name: null},
  ],
  file_name: 'Example Fight Night - Prelims.mkv',
  definition: '1080p',
  is_hdr: false,
  size: 4_200_000_000,
  audio_languages: ['en'],
  download_url: '/api/media-files/prelims/download?token=abc',
};
const EPUB: Download = {
  kind: 'ebook',
  media_file_id: 'epub',
  parts: [],
  file_name: 'Example Book.epub',
  format: 'epub',
  kindle_refusal: null,
  size: 1_300_000,
  download_url: '/api/media-files/epub/download?token=abc',
};
const MOVIE: NextMedia = {
  id: 'movie',
  group_number: null,
  number_in_group: null,
  is_in_library: true,
  can_resume: false,
};
// biome-ignore-end lint/style/useNamingConvention: the API's fields are snake_case

const t = createI18n('en-US').getFixedT('en-US', 'core');

beforeEach(() => {
  client.setConfig({baseUrl: 'https://watchclub.example.com'});
});

afterEach(() => {
  vi.unstubAllGlobals();
  onlineManager.setOnline(true);
});

describe('downloadableMediaId', () => {
  it('is the Media of a Movie or a Sports Event in the Library', () => {
    expect(downloadableMediaId('movie', MOVIE)).toBe('movie');
    expect(downloadableMediaId('sports_event', MOVIE)).toBe('movie');
  });

  it('is null outside the Library, until it loads, and where Download shows elsewhere', () => {
    // biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
    expect(downloadableMediaId('movie', {...MOVIE, is_in_library: false})).toBeNull();
    expect(downloadableMediaId('movie', null)).toBeNull();
    expect(downloadableMediaId('tv_show', MOVIE)).toBeNull();
    expect(downloadableMediaId('book', MOVIE)).toBeNull();
  });
});

describe('askDownloadsMutation', () => {
  it('asks at each press, and hands the last answer to the pop-up', async () => {
    let downloads = [PRELIMS];
    const fetch = vi.fn(async (_request: Request) => Response.json(downloads));
    vi.stubGlobal('fetch', fetch);
    const queryClient = createQueryClient();
    const press = () => new MutationObserver(queryClient, askDownloadsMutation).mutate('media');

    await press();
    // An import brought another file meanwhile
    // biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
    downloads = [PRELIMS, {...PRELIMS, media_file_id: 'main-card'}];
    await press();

    expect(await queryClient.fetchQuery(downloadsQuery('media'))).toEqual(downloads);
    expect(fetch.mock.calls.map(([request]) => request.url)).toEqual([
      'https://watchclub.example.com/api/media/media/downloads',
      'https://watchclub.example.com/api/media/media/downloads',
    ]);
  });

  it('fails at once when the device is offline, without trying again', async () => {
    const fetch = vi.fn(() => Promise.reject(new TypeError('Failed to fetch')));
    vi.stubGlobal('fetch', fetch);
    onlineManager.setOnline(false);

    const pressed = new MutationObserver(createQueryClient(), askDownloadsMutation).mutate('media');

    await expect(pressed).rejects.toThrow();
    expect(fetch).toHaveBeenCalledOnce();
  });
});

describe('downloadOption', () => {
  it('names the Parts of a file, with a whole URL to open', () => {
    expect(downloadOption(PRELIMS, 'en-US', t)).toEqual({
      mediaFileId: 'prelims',
      partNames: 'Prelims, Part 2',
      name: '1080p',
      size: '4.2 GB',
      audioLanguages: 'English',
      fileName: 'Example Fight Night - Prelims.mkv',
      url: 'https://watchclub.example.com/api/media-files/prelims/download?token=abc',
    });
  });

  it('tells an ebook from the others by its format and its size', () => {
    expect(downloadOption(EPUB, 'en-US', t)).toMatchObject({
      partNames: '',
      name: 'EPUB',
      size: '1.3 MB',
      audioLanguages: '',
      fileName: 'Example Book.epub',
    });
  });

  it("keeps the server's own path in the web app, which has no other Instance", () => {
    client.setConfig({baseUrl: undefined});

    const option = downloadOption({...PRELIMS, parts: []}, 'en-US', t);

    expect(option.url).toBe('/api/media-files/prelims/download?token=abc');
    expect(option.partNames).toBe('');
  });
});

describe('downloadFailureMessage', () => {
  it('only suggests to try again when it can help', () => {
    expect(
      downloadFailureMessage(new ApiError({code: 'not_in_library', message: 'No such file'}), t),
    ).toBe("We couldn't find this file.");
    expect(downloadFailureMessage(new TypeError('Failed to fetch'), t)).toBe(
      "We couldn't start the download. Try again in a moment.",
    );
  });
});
