/**
 * The test stack's API, which tests use to set up or put back what they don't test, signed in as
 * the Instance Administrator, or as another User they create.
 */
import {randomUUID} from 'node:crypto';
import {WORKTREE} from './worktree.ts';

/** The Instance Administrator, whom the dev seed creates. */
export const ADMIN = {username: 'admin', password: 'passw0rd'};

/** A language of WatchClub's interface, as the API names it. */
type Locale = 'en-US' | 'fr-FR';

/** Sets the Instance Administrator's language. */
export async function setAdminLocale(locale: Locale): Promise<void> {
  const token = await signIn(ADMIN);
  const user = await call('GET', '/api/me', undefined, token);
  if (
    !hasProperty(user, 'preferences') ||
    typeof user.preferences !== 'object' ||
    user.preferences === null
  ) {
    throw new Error("the API answered without the User's preferences");
  }
  await call('PUT', '/api/me/preferences', {...user.preferences, locale}, token);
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
  const adminToken = await signIn(ADMIN);
  // biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
  const invitation = await call('POST', '/api/invitations', {max_uses: 1}, adminToken);
  if (!hasProperty(invitation, 'code') || typeof invitation.code !== 'string') {
    throw new Error("the API answered without the Invitation's code");
  }

  const credentials = {username, password: ADMIN.password};
  const account = {...credentials, code: invitation.code, locale: 'en-US'};
  await call('POST', '/api/invitations/redeem', account);
  await markMovie(movieTmdbId, /* isWatched= */ true, await signIn(credentials));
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

  const {screenId, mediaFileId} = await playInNewPlayer(episodeId, token);
  // biome-ignore-start lint/style/useNamingConvention: the API's fields are snake_case
  const position = {screen_id: screenId, media_file_id: mediaFileId, position_seconds: seconds};
  // biome-ignore-end lint/style/useNamingConvention: the API's fields are snake_case
  await call('PUT', '/api/me/playback-session/position', position, token);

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
 * Plays an Episode of season 1 of the TV Show with this TMDB ID as the Instance Administrator, on
 * another of their devices.
 */
export async function playElsewhere(tvShowTmdbId: string, episodeNumber: number): Promise<void> {
  const token = await signIn(ADMIN);
  const {episodeId} = await findEpisode(tvShowTmdbId, episodeNumber, token);
  await playInNewPlayer(episodeId, token);
}

/**
 * Plays an Episode of season 1 of the TV Show with this TMDB ID as the Instance Administrator, on
 * another of their devices, then casts it. Returns the token that lets the TV take over.
 */
export async function prepareCast(
  tvName: string,
  tvShowTmdbId: string,
  episodeNumber: number,
): Promise<string> {
  const token = await signIn(ADMIN);
  const {episodeId} = await findEpisode(tvShowTmdbId, episodeNumber, token);
  const {screenId, mediaFileId} = await playInNewPlayer(episodeId, token);

  // biome-ignore-start lint/style/useNamingConvention: the API's fields are snake_case
  const shown = {
    screen_id: screenId,
    tv_name: tvName,
    media_id: episodeId,
    media_file_id: mediaFileId,
    position_seconds: 0,
    is_paused: false,
    tracks: null,
    quality: null,
  };
  // biome-ignore-end lint/style/useNamingConvention: the API's fields are snake_case
  return tokenOf(await call('POST', '/api/me/playback-session/cast', shown, token));
}

/** Plays a Media as a Player that just opened, and returns its ID and the first file it plays. */
async function playInNewPlayer(
  mediaId: string,
  token: string,
): Promise<{screenId: string; mediaFileId: string}> {
  const screenId = randomUUID();
  // biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
  const mediaToPlay = {screen_id: screenId, media_id: mediaId};
  const played = await call('PUT', '/api/me/playback-session', mediaToPlay, token);

  const playback = hasProperty(played, 'playback') ? played.playback : undefined;
  const files: unknown[] =
    hasProperty(playback, 'media_files') && Array.isArray(playback.media_files)
      ? playback.media_files
      : [];
  const file = files[0];
  if (!hasProperty(file, 'media_file_id') || typeof file.media_file_id !== 'string') {
    throw new Error('the API answered without a file to play');
  }
  return {screenId, mediaFileId: file.media_file_id};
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
