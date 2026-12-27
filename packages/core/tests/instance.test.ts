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

/**
 * Changes the Instance Name to "Movie Night" while a screen shows it, as only the queries in use
 * reload. The API answers the change with `answer`. Returns the mutation's outcome, the requests it
 * sent and the name the screen shows once it ends.
 */
async function rename(answer: Response) {
  let savedName = INSTANCE.name;
  const requests: string[] = [];
  vi.stubGlobal('fetch', async (request: Request) => {
    requests.push(`${request.method} ${new URL(request.url).pathname}`);
    if (request.method === 'PATCH') {
      const body: {name: string} = await request.json();
      if (answer.ok) {
        savedName = body.name;
      }
      return answer;
    }
    return Response.json({...INSTANCE, name: savedName});
  });
  const queryClient = new QueryClient();
  queryClient.setQueryData(getInstanceOptions().queryKey, INSTANCE);
  const instance = new QueryObserver(queryClient, {
    ...getInstanceOptions(),
    staleTime: Number.POSITIVE_INFINITY,
  });
  const unsubscribe = instance.subscribe(() => undefined);

  const [outcome] = await Promise.allSettled([
    new MutationObserver(queryClient, renameInstanceMutation).mutate('Movie Night'),
  ]);
  const shownName = instance.getCurrentResult().data?.name;
  unsubscribe();
  return {outcome, requests, shownName};
}

describe('renameInstanceMutation', () => {
  it('sends the name, then ends once the Instance is reloaded', async () => {
    const {outcome, requests, shownName} = await rename(new Response(null, {status: 204}));

    expect(outcome).toEqual({status: 'fulfilled', value: null});
    expect(requests).toEqual(['PATCH /api/instance', 'GET /api/instance']);
    expect(shownName).toBe('Movie Night');
  });

  it.each([
    [{code: 'name_empty', message: 'the name is empty'}, 'empty'],
    [{code: 'name_too_long', max: 30, message: 'the name is too long'}, 'too_long'],
  ])(
    'resolves to the problem of a refused name, without reloading the Instance: %o',
    async (body, problem) => {
      const {outcome, requests} = await rename(Response.json(body, {status: 422}));

      expect(outcome).toEqual({status: 'fulfilled', value: problem});
      expect(requests).toEqual(['PATCH /api/instance']);
    },
  );

  it('fails when the API fails otherwise, without reloading the Instance', async () => {
    const body = {code: 'internal_error', message: 'internal error'};

    const {outcome, requests} = await rename(Response.json(body, {status: 500}));

    expect(outcome).toMatchObject({status: 'rejected', reason: {code: 'internal_error'}});
    expect(requests).toEqual(['PATCH /api/instance']);
  });
});
