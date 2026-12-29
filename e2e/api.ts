/**
 * The test stack's API, which tests use to set up or put back what they don't test, signed in as
 * the Instance Administrator, or as another User they create.
 */
import {randomUUID} from 'node:crypto';
import {WORKTREE} from './worktree.ts';

/** The Instance Administrator, whom the dev seed creates. */
export const ADMIN = {username: 'admin', password: 'passw0rd'};

/** A language of WatchClub's interface, as the API names it. */
type Locale = 'en-US' | 'fr-FR' | 'pl-PL';

/** Sets the Instance Administrator's language. */
export async function setAdminLocale(locale: Locale): Promise<void> {
  await changeAdminPreferences({locale});
}

/** Sets the audio language that videos start with for the Instance Administrator. */
export async function setAdminAudioLanguage(audioLanguage: 'original' | 'fr'): Promise<void> {
  // biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
  await changeAdminPreferences({audio_language: audioLanguage});
}

/** Changes these preferences of the Instance Administrator, and keeps the others. */
async function changeAdminPreferences(changes: object): Promise<void> {
  const token = await signIn(ADMIN);
  const user = await call('GET', '/api/me', undefined, token);
  if (
    !hasProperty(user, 'preferences') ||
    typeof user.preferences !== 'object' ||
    user.preferences === null
  ) {
    throw new Error("the API answered without the User's preferences");
  }
  await call('PUT', '/api/me/preferences', {...user.preferences, ...changes}, token);
}

/**
 * Makes one Episode of season 1 the only one the Instance Administrator watched of the TV Show with
 * this TMDB ID.
 */
export async function watchOnlyEpisode(tvShowTmdbId: string, episodeNumber: number): Promise<void> {
  const token = await signIn(ADMIN);
  const {tvShowId, episodeId} = await findEpisode(tvShowTmdbId, episodeNumber, token);

  const watchedPath = `/api/contents/${tvShowId}/watched`;
  // biome-ignore-start lint/style/useNamingConvention: the API's fields are snake_case
  await call('PUT', watchedPath, {is_watched: false, scope: {kind: 'all'}}, token);
  const scope = {kind: 'media', media_id: episodeId};
  await call('PUT', watchedPath, {is_watched: true, scope}, token);
  // biome-ignore-end lint/style/useNamingConvention: the API's fields are snake_case
}

/** Makes the Movie with this TMDB ID one that the Instance Administrator hasn't watched. */
export async function markMovieNotWatched(movieTmdbId: string): Promise<void> {
  await markMovie(movieTmdbId, /* isWatched= */ false, await signIn(ADMIN));
}

/** Creates a User with this username, who marks the Movie with this TMDB ID as watched. */
export async function watchMovieAsNewUser(movieTmdbId: string, username: string): Promise<void> {
  await markMovie(movieTmdbId, /* isWatched= */ true, await createUser(username));
}

/**
 * Plays an Episode of season 1 of the TV Show with this TMDB ID to its end, as the User whose session's
 * token it is.
 */
export async function finishEpisodeAs(
  token: string,
  tvShowTmdbId: string,
  episodeNumber: number,
): Promise<void> {
  const {episodeId} = await findEpisode(tvShowTmdbId, episodeNumber, token);
  const version = await suggestedVersion(episodeId, token);
  // A second into it first, as it only counts as finished by playing
  await stopAt(version, /* seconds= */ 1, token);
  await stopAt(version, /* seconds= */ 86_400, token);
}

/** Creates a User with this username, and returns their session's token. */
export async function createUser(username: string): Promise<string> {
  const adminToken = await signIn(ADMIN);
  // biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
  const invitation = await call('POST', '/api/invitations', {max_uses: 1}, adminToken);
  if (!hasProperty(invitation, 'code') || typeof invitation.code !== 'string') {
    throw new Error("the API answered without the Invitation's code");
  }

  const credentials = {username, password: ADMIN.password};
  const account = {...credentials, code: invitation.code, locale: 'en-US'};
  await call('POST', '/api/invitations/redeem', account);
  return signIn(credentials);
}

/** Marks the Movie with this TMDB ID as watched, or not, by the User whose session's token it is. */
async function markMovie(movieTmdbId: string, isWatched: boolean, token: string): Promise<void> {
  const movieId = idOf(await call('GET', `/api/contents/movie/${movieTmdbId}`, undefined, token));
  // biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
  const mark = {is_watched: isWatched, scope: {kind: 'all'}};
  await call('PUT', `/api/contents/${movieId}/watched`, mark, token);
}

/** An Episode that the Instance Administrator stopped in the middle of. */
interface StartedEpisode {
  /** Returns how far they are into it, from 0 to 100, or null once they finished it */
  watchedPercent: () => Promise<number | null>;
}

/**
 * Makes one Episode of season 1 the only one the Instance Administrator started of the TV Show with
 * this TMDB ID: they stopped at this second of its video.
 */
export async function stopInEpisode(
  tvShowTmdbId: string,
  episodeNumber: number,
  seconds: number,
): Promise<StartedEpisode> {
  const token = await signIn(ADMIN);
  const {tvShowId, episodeId} = await findEpisode(tvShowTmdbId, episodeNumber, token);

  // biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
  const notWatched = {is_watched: false, scope: {kind: 'all'}};
  await call('PUT', `/api/contents/${tvShowId}/watched`, notWatched, token);

  await stopAt(await suggestedVersion(episodeId, token), seconds, token);

  return {
    watchedPercent: async () => {
      const progressPath = `/api/contents/${tvShowId}/watch-progress`;
      const progressByMedia = await call('GET', progressPath, undefined, token);
      const progress = hasProperty(progressByMedia, episodeId) ? progressByMedia[episodeId] : null;
      return hasProperty(progress, 'percent') && typeof progress.percent === 'number'
        ? progress.percent
        : null;
    },
  };
}

/**
 * Makes one Episode of season 1 the only one the Instance Administrator watched of the TV Show with
 * this TMDB ID, as they played this file of it to its end.
 */
export async function finishEpisode(
  tvShowTmdbId: string,
  episodeNumber: number,
  fileName: string,
): Promise<void> {
  const token = await signIn(ADMIN);
  const {tvShowId, episodeId} = await findEpisode(tvShowTmdbId, episodeNumber, token);
  // biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
  const notWatched = {is_watched: false, scope: {kind: 'all'}};
  await call('PUT', `/api/contents/${tvShowId}/watched`, notWatched, token);

  const version = (await listVersions(episodeId, token)).find(each => each.fileName === fileName);
  if (version === undefined) {
    throw new Error(`Episode ${episodeNumber} has no file ${fileName}`);
  }
  await stopAt(version, /* seconds= */ 86_400, token);
}

/**
 * Returns the name of the file that Play suggests to the Instance Administrator, for an Episode of
 * season 1 of the TV Show with this TMDB ID: the one they last played, once they played one.
 */
export async function suggestedFile(tvShowTmdbId: string, episodeNumber: number): Promise<string> {
  const token = await signIn(ADMIN);
  const {episodeId} = await findEpisode(tvShowTmdbId, episodeNumber, token);
  return (await suggestedVersion(episodeId, token)).fileName;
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

/**
 * Plays an Episode of season 1 of the TV Show with this TMDB ID on a new Screen of the User whose
 * session's token it is, which takes over from the one that plays.
 */
export async function playOnNewScreen(
  tvShowTmdbId: string,
  episodeNumber: number,
  screen: NamedScreen,
  token: string,
): Promise<PlayedOnScreen> {
  const {episodeId} = await findEpisode(tvShowTmdbId, episodeNumber, token);
  const version = await suggestedVersion(episodeId, token);
  return playVersion(version, screen, token);
}

/**
 * Creates a Playlist of the Instance Administrator, with this name, and puts this many of the
 * Library's Movies in it.
 */
export async function createPlaylist(name: string, movieCount = 0): Promise<void> {
  const token = await signIn(ADMIN);
  const playlistId = idOf(await call('POST', '/api/playlists', {name}, token));
  if (movieCount === 0) {
    return;
  }

  const library = await call('GET', '/api/library?content_type=movie', undefined, token);
  if (!hasProperty(library, 'contents') || !Array.isArray(library.contents)) {
    throw new Error("the API answered without the Library's Movies");
  }
  const movies: unknown[] = library.contents;
  if (movies.length < movieCount) {
    throw new Error(`the Library has ${movies.length} Movies, not the ${movieCount} to add`);
  }
  for (const movie of movies.slice(0, movieCount)) {
    await call('PUT', `/api/playlists/${playlistId}/items/${idOf(movie)}`, undefined, token);
  }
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

/** Plays a Version up to this second, or to its end, on a new Screen that then leaves. */
async function stopAt(version: Version, seconds: number, token: string): Promise<void> {
  const screen: NamedScreen = {kind: 'browser', name: 'Firefox on Linux'};
  const {screenToken} = await playVersion(version, screen, token);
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

/** Plays a Version on a new Screen, in place of the one that plays. */
async function playVersion(
  {mediaFileId}: Version,
  screen: NamedScreen,
  token: string,
): Promise<PlayedOnScreen> {
  const toPlay = {
    screen: {id: randomUUID(), ...screen},
    // biome-ignore-start lint/style/useNamingConvention: the API's fields are snake_case
    media_file_id: mediaFileId,
    take_over: true,
    // biome-ignore-end lint/style/useNamingConvention: the API's fields are snake_case
  };
  const played = await call('PUT', '/api/me/playback-session', toPlay, token);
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

/** Finds an Episode of season 1 of the TV Show with this TMDB ID. */
async function findEpisode(
  tvShowTmdbId: string,
  episodeNumber: number,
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
export async function signIn(credentials: {username: string; password: string}): Promise<string> {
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
