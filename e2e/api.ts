/**
 * The test stack's API, which tests use to create their User, and to set up what they don't test. It
 * acts as that User, and as the Instance Administrator only for what the User can't do.
 */
import {randomUUID} from 'node:crypto';
import {WORKTREE} from './worktree.ts';

/** The Instance Administrator, whom the dev seed creates. */
export const ADMIN = {username: 'admin', password: 'passw0rd'};

/** A User that a test creates for itself, signed in to the API. */
export interface TestUser {
  username: string;
  password: string;
  /** Their session's token */
  token: string;
}

/** An Episode of season 1 of a TV Show. */
export interface EpisodeRef {
  tvShowTmdbId: string;
  episodeNumber: number;
}

/** Creates a User. */
export async function createUser(): Promise<TestUser> {
  const adminToken = await signIn(ADMIN);
  // biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
  const invitation = await call('POST', '/api/invitations', {max_uses: 1}, adminToken);
  if (!hasProperty(invitation, 'code') || typeof invitation.code !== 'string') {
    throw new Error("the API answered without the Invitation's code");
  }

  // The tests of a run, and their retries, share the test database
  const username = `lea_${randomUUID().slice(0, 8)}`;
  const credentials = {username, password: 'passw0rd'};
  const account = {...credentials, code: invitation.code, locale: 'en-US'};
  await call('POST', '/api/invitations/redeem', account);
  return {...credentials, token: await signIn(credentials)};
}

/** Makes the Episode the only one of its TV Show that the User watched. */
export async function watchOnlyEpisode(user: TestUser, episode: EpisodeRef): Promise<void> {
  const {tvShowId, episodeId} = await findEpisode(episode, user.token);

  const watchedPath = `/api/contents/${tvShowId}/watched`;
  // biome-ignore-start lint/style/useNamingConvention: the API's fields are snake_case
  await call('PUT', watchedPath, {is_watched: false, scope: {kind: 'all'}}, user.token);
  const scope = {kind: 'media', media_id: episodeId};
  await call('PUT', watchedPath, {is_watched: true, scope}, user.token);
  // biome-ignore-end lint/style/useNamingConvention: the API's fields are snake_case
}

/** An Episode that a User stopped in the middle of. */
interface StartedEpisode {
  /** Returns how far they are into it, from 0 to 100, or null once they finished it */
  watchedPercent: () => Promise<number | null>;
}

/** Has the User stop at this second of the Episode's video. */
export async function stopInEpisode(
  user: TestUser,
  episode: EpisodeRef,
  seconds: number,
): Promise<StartedEpisode> {
  const {tvShowId, episodeId} = await findEpisode(episode, user.token);
  await stopAt(user, await suggestedVersion(episodeId, user.token), seconds);

  return {
    watchedPercent: async () => {
      const progressPath = `/api/contents/${tvShowId}/watch-progress`;
      const progressByMedia = await call('GET', progressPath, undefined, user.token);
      const progress = hasProperty(progressByMedia, episodeId) ? progressByMedia[episodeId] : null;
      return hasProperty(progress, 'percent') && typeof progress.percent === 'number'
        ? progress.percent
        : null;
    },
  };
}

/** Has the User play the Episode to its end, in this file or the one that Play suggests. */
export async function finishEpisode(
  user: TestUser,
  episode: EpisodeRef,
  fileName?: string,
): Promise<void> {
  const {episodeId} = await findEpisode(episode, user.token);
  const versions = await listVersions(episodeId, user.token);
  const version =
    fileName === undefined ? versions[0] : versions.find(each => each.fileName === fileName);
  if (version === undefined) {
    throw new Error(`Episode ${episode.episodeNumber} has no file ${fileName ?? ''}`);
  }

  // A second into it first, as it only counts as finished by playing
  await stopAt(user, version, /* seconds= */ 1);
  await stopAt(user, version, /* seconds= */ 86_400);
}

/**
 * Returns the name of the file that Play suggests to the User for the Episode: the one they last
 * played, once they played one.
 */
export async function suggestedFile(user: TestUser, episode: EpisodeRef): Promise<string> {
  const {episodeId} = await findEpisode(episode, user.token);
  return (await suggestedVersion(episodeId, user.token)).fileName;
}

/** A Screen, as the API describes it. */
interface NamedScreen {
  kind: 'browser' | 'phone' | 'tv';
  name: string;
}

/** The Media File that a Screen plays, once its User pressed Play on it. */
interface PlayedOnScreen {
  mediaFileId: string;
  /** Signs what the Screen asks */
  screenToken: string;
}

/** Plays the Episode on a new Screen of the User, which takes over from the one that plays. */
export async function playOnNewScreen(
  user: TestUser,
  episode: EpisodeRef,
  screen: NamedScreen,
): Promise<PlayedOnScreen> {
  const {episodeId} = await findEpisode(episode, user.token);
  return playVersion(user, await suggestedVersion(episodeId, user.token), screen);
}

/** The address that the test stack's emails come from. */
export const SENDER_ADDRESS = 'books@watchclub.example';

/** Has the test stack send its emails through the Mail Server on this port of this machine. */
export async function setUpMailServer(port: number): Promise<void> {
  const settings = {
    // biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
    sender_address: SENDER_ADDRESS,
    host: '127.0.0.1',
    port,
    security: 'none',
    credentials: null,
  };
  await call('PUT', '/api/instance/mail-server', settings, await signIn(ADMIN));
}

/** Leaves the test stack without a Mail Server, as it starts. */
export async function turnOffMailServer(): Promise<void> {
  await call('DELETE', '/api/instance/mail-server', undefined, await signIn(ADMIN));
}

/** Removes every Kindle of the Instance Administrator. */
export async function removeAdminKindles(): Promise<void> {
  const token = await signIn(ADMIN);
  const answer = await call('GET', '/api/me/kindles', undefined, token);
  if (!hasProperty(answer, 'kindles') || !Array.isArray(answer.kindles)) {
    throw new Error('the API answered without the Kindles');
  }
  const kindles: unknown[] = answer.kindles;
  for (const kindle of kindles) {
    await call('DELETE', `/api/me/kindles/${idOf(kindle)}`, undefined, token);
  }
}

/** A Problem Report, as the Instance Administrator reads it. */
export interface ProblemReport {
  category: unknown;
  positionSeconds: unknown;
  subtitles: unknown;
  quality: unknown;
  device: unknown;
}

/** Returns the open Problem Report with these details, or undefined while there's none. */
export async function findProblemReport(details: string): Promise<ProblemReport | undefined> {
  const reports = await call('GET', '/api/problem-reports', undefined, await signIn(ADMIN));
  if (!Array.isArray(reports)) {
    throw new Error('the API answered without the Problem Reports');
  }
  const report: unknown = reports.find(
    (each: unknown) => hasProperty(each, 'comment') && each.comment === details,
  );
  const field = (name: string) => (hasProperty(report, name) ? report[name] : undefined);
  return report === undefined
    ? undefined
    : {
        category: field('category'),
        positionSeconds: field('position_seconds'),
        subtitles: field('subtitles'),
        quality: field('quality'),
        device: field('device'),
      };
}

/** A Version of a Media. */
interface Version {
  mediaFileId: string;
  fileName: string;
}

/** Has the User play a Version up to this second, or to its end, on a new Screen that then leaves. */
async function stopAt(user: TestUser, version: Version, seconds: number): Promise<void> {
  const screen: NamedScreen = {kind: 'browser', name: 'Firefox on Linux'};
  const {screenToken} = await playVersion(user, version, screen);
  await savePosition(version.mediaFileId, seconds, screenToken);
}

/** Saves that the User is at this second of the Media File, as the Screen that plays it. */
export async function savePosition(
  mediaFileId: string,
  seconds: number,
  screenToken: string,
): Promise<void> {
  // biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
  const position = {media_file_id: mediaFileId, position_seconds: seconds};
  await call('PUT', '/api/screen/position', position, screenToken);
}

/** Plays a Version on a new Screen of the User, in place of the one that plays. */
async function playVersion(
  user: TestUser,
  {mediaFileId}: Version,
  screen: NamedScreen,
): Promise<PlayedOnScreen> {
  const toPlay = {
    screen: {id: randomUUID(), ...screen},
    // biome-ignore-start lint/style/useNamingConvention: the API's fields are snake_case
    media_file_id: mediaFileId,
    take_over: true,
    // biome-ignore-end lint/style/useNamingConvention: the API's fields are snake_case
  };
  const played = await call('PUT', '/api/me/playback-session', toPlay, user.token);
  if (!hasProperty(played, 'screen_token') || typeof played.screen_token !== 'string') {
    throw new Error('the API answered without a Screen token');
  }
  return {mediaFileId, screenToken: played.screen_token};
}

/** Returns the Version of the Media that Play suggests. */
async function suggestedVersion(mediaId: string, token: string): Promise<Version> {
  const [suggested] = await listVersions(mediaId, token);
  if (suggested === undefined) {
    throw new Error('the API answered without a Version');
  }
  return suggested;
}

/** Returns the Versions of the Media, the suggested one first. */
async function listVersions(mediaId: string, token: string): Promise<Version[]> {
  const versions = await call('GET', `/api/media/${mediaId}/versions`, undefined, token);
  if (!Array.isArray(versions)) {
    throw new Error("the API answered without the Media's Versions");
  }
  return versions.map((version: unknown) => {
    if (
      !hasProperty(version, 'media_file_id') ||
      typeof version.media_file_id !== 'string' ||
      !hasProperty(version, 'file_name') ||
      typeof version.file_name !== 'string'
    ) {
      throw new Error('the API answered without the file of a Version');
    }
    return {mediaFileId: version.media_file_id, fileName: version.file_name};
  });
}

/** Finds the Episode and its TV Show. */
async function findEpisode(
  {tvShowTmdbId, episodeNumber}: EpisodeRef,
  token: string,
): Promise<{tvShowId: string; episodeId: string}> {
  const tvShowPath = `/api/contents/tv_show/${tvShowTmdbId}`;
  const tvShowId = idOf(await call('GET', tvShowPath, undefined, token));

  const media = await call('GET', `/api/contents/${tvShowId}/media`, undefined, token);
  if (!Array.isArray(media)) {
    throw new Error("the API answered without the TV Show's Episodes");
  }
  const episodes: unknown[] = media;
  const episode = episodes.find(
    item =>
      hasProperty(item, 'group_number') &&
      item.group_number === 1 &&
      hasProperty(item, 'number_in_group') &&
      item.number_in_group === episodeNumber,
  );
  if (episode === undefined) {
    throw new Error(`the TV Show has no Episode ${episodeNumber} in season 1`);
  }
  return {tvShowId, episodeId: idOf(episode)};
}

/** Signs a User in, and returns their session's token. */
async function signIn(credentials: {username: string; password: string}): Promise<string> {
  return tokenOf(await call('POST', '/api/auth/login/token', credentials));
}

/** Returns the token that the API answered. */
function tokenOf(value: unknown): string {
  if (!hasProperty(value, 'token') || typeof value.token !== 'string') {
    throw new Error('the API answered without a token');
  }
  return value.token;
}

/** Returns the ID of what the API answered, such as a Content. */
function idOf(value: unknown): string {
  if (!hasProperty(value, 'id') || typeof value.id !== 'string') {
    throw new Error('the API answered without an ID');
  }
  return value.id;
}

/**
 * Calls the API, and returns its answer's JSON, or undefined when it answers without any. Throws
 * when it fails.
 */
async function call(method: string, path: string, body?: object, token?: string): Promise<unknown> {
  const headers = new Headers({'Content-Type': 'application/json'});
  if (token !== undefined) {
    headers.set('Authorization', `Bearer ${token}`);
  }
  const response = await fetch(new URL(path, WORKTREE.apiUrl), {
    method,
    headers,
    body: body === undefined ? undefined : JSON.stringify(body),
  });
  if (!response.ok) {
    throw new Error(`${method} ${path} answered ${response.status}: ${await response.text()}`);
  }
  if (response.status === 204) {
    return undefined;
  }
  const answer: unknown = await response.json();
  return answer;
}

/** Returns whether the value is an object with the property. */
export function hasProperty<Key extends string>(
  value: unknown,
  key: Key,
): value is Record<Key, unknown> {
  return typeof value === 'object' && value !== null && key in value;
}
