import {MutationObserver} from '@tanstack/react-query';
import {client, type MailServerSettings} from '@watchclub/api';
import {afterEach, expect, it, vi} from 'vitest';
import {kindlesQuery} from '../../src/kindles/kindles';
import {setUpMailServerMutation} from '../../src/mail-server/mail-server';
import {createQueryClient} from '../../src/query-client';

client.setConfig({baseUrl: 'https://watchclub.example.com'});

const SETTINGS: MailServerSettings = {
  // biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
  sender_address: 'books@watchclub.example',
  host: 'smtp.example.com',
  port: 465,
  security: 'tls',
  credentials: null,
};

afterEach(() => {
  vi.unstubAllGlobals();
});

/** Saves the settings with an API that answers this, with the Kindles already loaded. */
async function setUp(answer: Response) {
  vi.stubGlobal('fetch', () => Promise.resolve(answer));
  const queryClient = createQueryClient();
  // biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
  queryClient.setQueryData(kindlesQuery.queryKey, {sender_address: null, kindles: []});
  const saving = new MutationObserver(queryClient, setUpMailServerMutation).mutate(SETTINGS);
  const outcome = await saving.catch((error: unknown) => error);
  const reloadsKindles = queryClient.getQueryState(kindlesQuery.queryKey)?.isInvalidated;
  return {outcome, reloadsKindles};
}

it('reloads the Kindles once saved, as Books can now be sent', async () => {
  const saved = await setUp(new Response(null, {status: 204}));

  expect(saved).toEqual({outcome: null, reloadsKindles: true});
});

it("resolves to the API's problem with the settings", async () => {
  const problem = {code: 'credentials_refused', message: 'Refused'};

  const refused = await setUp(Response.json(problem, {status: 422}));

  expect(refused).toEqual({outcome: 'credentials_refused', reloadsKindles: false});
});

it('fails for anything else', async () => {
  const {outcome} = await setUp(
    Response.json({code: 'internal_error', message: 'Internal'}, {status: 500}),
  );

  expect(outcome).toBeInstanceOf(Error);
});
