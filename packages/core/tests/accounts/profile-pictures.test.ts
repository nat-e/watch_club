import {MutationObserver, QueryClient} from '@tanstack/react-query';
import {ApiError, type CurrentUser, client, UnexpectedError} from '@watchclub/api';
import {afterEach, describe, expect, it, vi} from 'vitest';
import {currentUserQuery, forgetCurrentUser, setCurrentUser} from '../../src/accounts/current-user';
import {
  profilePicturePath,
  removeProfilePictureMutation,
  saveProfilePictureMutation,
  useSaveProfilePictureError,
} from '../../src/accounts/profile-pictures';
import enUs from '../../src/l10n/en-us';

vi.mock('react-i18next', async () => {
  const {createI18n} = await import('../../src/l10n');
  return {
    useTranslation: () => ({
      t: createI18n('en-US', 'web', {'en-US': {}, 'fr-FR': {}, 'pl-PL': {}}).t,
    }),
  };
});

// biome-ignore-start lint/style/useNamingConvention: the API uses snake_case field names
const ALICE: CurrentUser = {
  id: '0190c0de-0000-7000-8000-000000000001',
  profile_picture_id: null,
  is_instance_administrator: false,
  preferences: {
    locale: 'en-US',
    audio_language: 'original',
    subtitle_language: 'en',
    languages_without_subtitles: ['en'],
    prefers_sdh: false,
  },
  username: 'alice',
};
const ALICE_WITH_PICTURE: CurrentUser = {
  ...ALICE,
  profile_picture_id: '5a0de4c1-6d0f-4c4e-9b1c-6d1f0e6f2a3b',
};
// biome-ignore-end lint/style/useNamingConvention: the API uses snake_case field names

const BOB: CurrentUser = {...ALICE, id: '0190c0de-0000-7000-8000-000000000002', username: 'bob'};

const PICTURE = new Uint8Array([0xff, 0xd8, 0xff]);

client.setConfig({baseUrl: 'https://watchclub.example.com'});

afterEach(() => {
  vi.unstubAllGlobals();
});

/** Answers each request like the API, and returns the requests received. */
function acceptChanges(): Request[] {
  const received: Request[] = [];
  vi.stubGlobal('fetch', (request: Request) => {
    received.push(request);
    return Promise.resolve(Response.json(request.method === 'PUT' ? ALICE_WITH_PICTURE : ALICE));
  });
  return received;
}

async function signIn(user: CurrentUser): Promise<QueryClient> {
  const queryClient = new QueryClient();
  await setCurrentUser(queryClient, user);
  return queryClient;
}

function save(queryClient: QueryClient, picture: Blob | Uint8Array = PICTURE) {
  return new MutationObserver(queryClient, saveProfilePictureMutation).mutate({
    userId: ALICE.id,
    picture,
  });
}

function remove(queryClient: QueryClient) {
  return new MutationObserver(queryClient, removeProfilePictureMutation).mutate({userId: ALICE.id});
}

describe('profilePicturePath', () => {
  it('is the path of the API', () => {
    expect(profilePicturePath('5a0de4c1')).toBe('/api/profile-pictures/5a0de4c1');
  });
});

describe('saveProfilePictureMutation', () => {
  it('sends the bytes as they are, from either app', async () => {
    const received = acceptChanges();
    const queryClient = await signIn(ALICE);

    await save(queryClient, PICTURE);
    await save(queryClient, new Blob([PICTURE], {type: 'image/jpeg'}));

    expect(received).toHaveLength(2);
    for (const request of received) {
      expect(request.method).toBe('PUT');
      expect(request.headers.get('Content-Type')).toBe('application/octet-stream');
      expect(await request.bytes()).toEqual(PICTURE);
    }
  });

  it('updates the current User, and marks the other answers as old', async () => {
    acceptChanges();
    const queryClient = await signIn(ALICE);
    queryClient.setQueryData(['conversations'], []);

    await save(queryClient);

    expect(queryClient.getQueryData(currentUserQuery.queryKey)).toEqual(ALICE_WITH_PICTURE);
    expect(queryClient.getQueryState(currentUserQuery.queryKey)?.isInvalidated).toBe(false);
    expect(queryClient.getQueryState(['conversations'])?.isInvalidated).toBe(true);
  });
});

describe('removeProfilePictureMutation', () => {
  it('updates the current User, and marks the other answers as old', async () => {
    acceptChanges();
    const queryClient = await signIn(ALICE_WITH_PICTURE);
    queryClient.setQueryData(['conversations'], []);

    await remove(queryClient);

    expect(queryClient.getQueryData(currentUserQuery.queryKey)).toEqual(ALICE);
    expect(queryClient.getQueryState(['conversations'])?.isInvalidated).toBe(true);
  });

  it('waits for the end of a save', async () => {
    const methods: string[] = [];
    let answerSave: (response: Response) => void = () => undefined;
    vi.stubGlobal('fetch', (request: Request) => {
      methods.push(request.method);
      return request.method === 'PUT'
        ? new Promise<Response>(resolve => {
            answerSave = resolve;
          })
        : Promise.resolve(Response.json(ALICE));
    });
    const queryClient = await signIn(ALICE);

    const saved = save(queryClient);
    const removed = remove(queryClient);
    await vi.waitFor(() => {
      expect(methods).toEqual(['PUT']);
    });
    answerSave(Response.json(ALICE_WITH_PICTURE));
    await Promise.all([saved, removed]);

    expect(methods).toEqual(['PUT', 'DELETE']);
    expect(queryClient.getQueryData(currentUserQuery.queryKey)).toEqual(ALICE);
  });
});

it('changes nothing once another User signed in', async () => {
  const received = acceptChanges();
  const queryClient = await signIn(ALICE);
  await forgetCurrentUser(queryClient);
  await setCurrentUser(queryClient, BOB);

  await expect(save(queryClient)).rejects.toThrow('signed out');
  await expect(remove(queryClient)).rejects.toThrow('signed out');

  expect(received).toEqual([]);
  expect(queryClient.getQueryData(currentUserQuery.queryKey)).toEqual(BOB);
});

describe('useSaveProfilePictureError', () => {
  it('says what to do about each failure', () => {
    const messageOf = useSaveProfilePictureError();
    const failure = (code: string) => new ApiError({code, message: ''});

    expect(messageOf(failure('unreadable_image'))).toBe(enUs.profilePicture.unreadable);
    expect(messageOf(failure('payload_too_large'))).toBe(enUs.profilePicture.tooLarge);
    expect(messageOf(failure('internal'))).toBe(enUs.errors.somethingWentWrong);
    expect(messageOf(new UnexpectedError({cause: null}))).toBe(enUs.errors.somethingWentWrong);
  });
});
