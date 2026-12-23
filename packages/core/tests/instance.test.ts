import {MutationObserver, QueryClient, QueryObserver} from '@tanstack/react-query';
import {client, getInstanceOptions, type Instance} from '@watchclub/api';
import {afterEach, describe, expect, it, vi} from 'vitest';
import {checkInstanceName, renameInstanceMutation} from '../src/instance';

const INSTANCE: Instance = {
  name: 'WatchClub',
  version: '0.1.0',
  // biome-ignore-start lint/style/useNamingConvention: the API uses snake_case field names
  needs_setup: false,
  web_sentry_dsn: null,
  mobile_sentry_dsn: null,
  sentry_environment: 'production',
  // biome-ignore-end lint/style/useNamingConvention: the API uses snake_case field names
};

client.setConfig({baseUrl: 'https://watchclub.example.com'});

afterEach(() => {
  vi.unstubAllGlobals();
});

describe('checkInstanceName', () => {
  it('accepts 30 characters, without the spaces around them', () => {
    for (const character of ['a', 'é', '🍿']) {
      expect(checkInstanceName(` ${character.repeat(30)} `), character).toBeNull();
    }
  });

  it('refuses 31 characters', () => {
    expect(checkInstanceName('é'.repeat(31))).toBe('too_long');
  });

  it('refuses a name of only spaces', () => {
    expect(checkInstanceName('')).toBe('empty');
    expect(checkInstanceName('   ')).toBe('empty');
  });
});

describe('renameInstanceMutation', () => {
  it('sends the name, then ends once the Instance is reloaded', async () => {
    let savedName = INSTANCE.name;
    const requests: string[] = [];
    vi.stubGlobal('fetch', async (request: Request) => {
      requests.push(`${request.method} ${new URL(request.url).pathname}`);
      if (request.method === 'PATCH') {
        const body: {name: string} = await request.json();
        savedName = body.name;
        return new Response(null, {status: 204});
      }
      return Response.json({...INSTANCE, name: savedName});
    });
    const queryClient = new QueryClient();
    queryClient.setQueryData(getInstanceOptions().queryKey, INSTANCE);
    // A screen that shows the name, as only the queries in use reload
    const instance = new QueryObserver(queryClient, {
      ...getInstanceOptions(),
      staleTime: Number.POSITIVE_INFINITY,
    });
    const unsubscribe = instance.subscribe(() => undefined);

    await new MutationObserver(queryClient, renameInstanceMutation).mutate('Movie Night');

    expect(requests).toEqual(['PATCH /api/instance', 'GET /api/instance']);
    expect(instance.getCurrentResult().data?.name).toBe('Movie Night');
    unsubscribe();
  });
});
