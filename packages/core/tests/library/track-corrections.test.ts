import {MutationObserver, QueryObserver} from '@tanstack/react-query';
import {client, hasCode} from '@watchclub/api';
import {afterEach, describe, expect, it, vi} from 'vitest';
import {DEFAULT_MEDIA_BROWSER_QUERY, mediaFilesQuery} from '../../src/library/media-files';
import {
  type CorrectableDetails,
  type CorrectableTrack,
  trackCorrectionMutation,
} from '../../src/library/track-corrections';
import {createQueryClient} from '../../src/query-client';

client.setConfig({baseUrl: 'https://watchclub.example.com'});

afterEach(() => {
  vi.unstubAllGlobals();
});

describe('trackCorrectionMutation', () => {
  const detected: CorrectableDetails = {language: 'en', isForced: false, isSdh: false};
  const audioTrack: CorrectableTrack = {
    id: 'track-1',
    mediaFileId: 'file-1',
    kind: 'audio',
    details: detected,
    detected,
  };

  /**
   * Answers every request, a correction with this status and body, and returns the requests sent so
   * far, such as "PUT /api/… {…}".
   */
  function answerCorrections(status: number, body: unknown): string[] {
    const requests: string[] = [];
    vi.stubGlobal('fetch', async (request: Request) => {
      const {pathname} = new URL(request.url);
      requests.push([request.method, pathname, await request.text()].join(' ').trim());
      return request.method === 'PUT'
        ? new Response(body === null ? null : JSON.stringify(body), {
            status,
            headers: {'Content-Type': 'application/json'},
          })
        : Response.json({});
    });
    return requests;
  }

  it("sends an Audio Track's language, then reloads the Media Browser", async () => {
    const requests = answerCorrections(204, null);
    const queryClient = createQueryClient();
    const mediaBrowser = new QueryObserver(
      queryClient,
      mediaFilesQuery(DEFAULT_MEDIA_BROWSER_QUERY),
    );
    const unsubscribe = mediaBrowser.subscribe(() => undefined);
    await vi.waitFor(() => {
      expect(mediaBrowser.getCurrentResult().isSuccess).toBe(true);
    });

    await new MutationObserver(queryClient, trackCorrectionMutation).mutate({
      track: audioTrack,
      details: {...detected, language: 'da'},
    });

    expect(requests).toEqual([
      'GET /api/media-files',
      'PUT /api/media-files/file-1/audio-tracks/track-1/correction {"language":"da"}',
      'GET /api/media-files',
    ]);
    unsubscribe();
  });

  it("sends a Text Track's details", async () => {
    const requests = answerCorrections(204, null);

    await new MutationObserver(createQueryClient(), trackCorrectionMutation).mutate({
      track: {...audioTrack, kind: 'text'},
      details: {language: 'da', isForced: false, isSdh: true},
    });

    expect(requests).toEqual([
      'PUT /api/media-files/file-1/text-tracks/track-1/correction {"language":"da","is_forced":false,"is_sdh":true}',
    ]);
  });

  it('leaves the detected language as it is, which can have a tag the server never saves', async () => {
    const requests = answerCorrections(204, null);
    const inTagalog: CorrectableDetails = {...detected, language: 'tl'};

    await new MutationObserver(createQueryClient(), trackCorrectionMutation).mutate({
      track: {...audioTrack, kind: 'text', details: inTagalog, detected: inTagalog},
      details: {...inTagalog, isSdh: true},
    });

    expect(requests).toEqual([
      'PUT /api/media-files/file-1/text-tracks/track-1/correction {"language":null,"is_forced":false,"is_sdh":true}',
    ]);
  });

  it("fails with the API's error once the file was read again", async () => {
    answerCorrections(404, {code: 'not_found', message: 'no such track in the Media File'});

    const correction = new MutationObserver(createQueryClient(), trackCorrectionMutation).mutate({
      track: audioTrack,
      details: {...detected, language: 'da'},
    });

    await expect(correction).rejects.toSatisfy(error => hasCode(error, 'not_found'));
  });
});
