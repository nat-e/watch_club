import type {QueryClient} from '@tanstack/react-query';
import {client} from '@watchclub/api';
import {afterEach, beforeEach, describe, expect, it, vi} from 'vitest';
import {createScreenId, playbackSessionQuery} from '../../src/playback-sessions/playback-session';
import {createQueryClient} from '../../src/query-client';

client.setConfig({baseUrl: 'https://watchclub.example.com'});

let queryClient: QueryClient;

beforeEach(() => {
  queryClient = createQueryClient();
});

afterEach(() => {
  queryClient.clear();
  vi.unstubAllGlobals();
});

describe('playbackSessionQuery', () => {
  it("asks the Instance's address set after the module loaded, as the mobile app does", async () => {
    const fetch = vi.fn(async (_request: Request) => Response.json(null));
    vi.stubGlobal('fetch', fetch);

    await queryClient.fetchQuery(playbackSessionQuery);

    expect(fetch.mock.calls[0]?.[0].url).toBe(
      'https://watchclub.example.com/api/me/playback-session',
    );
  });
});

describe('createScreenId', () => {
  it('returns another UUID each time', () => {
    const id = createScreenId();

    expect(id).toMatch(/^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-8[0-9a-f]{3}-[0-9a-f]{12}$/);
    expect(createScreenId()).not.toBe(id);
  });
});
