/**
 * Sources: where WatchClub imports Media Files from, which the Instance Administrator manages. A
 * Filesystem Source is a folder on the server; the others are an Automation App: Radarr, Sonarr,
 * Sportarr or Chaptarr.
 */
import {mutationOptions, queryOptions} from '@tanstack/react-query';
import * as api from '@watchclub/api';

/** The kind of place WatchClub imports Media Files from. */
export type SourceType = api.Source['type'];

/** The Source Types, in the order screens show them. */
export const SOURCE_TYPES: readonly SourceType[] = [
  'filesystem',
  'radarr',
  'sonarr',
  'sportarr',
  'chaptarr',
];

/** The Media Types a Filesystem Source can bring, in the order screens list them. */
export const FILESYSTEM_MEDIA_TYPES: readonly api.MediaType[] = [
  'movie',
  'tv_show_episode',
  'sports_event',
  'ebook',
];

/** A Filesystem Source: a folder on the server. */
export type FilesystemSource = Extract<api.Source, {type: 'filesystem'}>;

/** A Automation App Source: Radarr, Sonarr, Sportarr or Chaptarr. */
export type ServarrSource = Extract<api.Source, {type: api.ServarrAppKind}>;

/** Returns whether the Source is an Automation App, rather than a folder. */
export function isServarrSource(source: api.Source): source is ServarrSource {
  return source.type !== 'filesystem';
}

/** The query of every Source, oldest first. */
export const sourcesQuery = queryOptions(api.listSourcesOptions());

/** A Source as a filter names it: by a short name, with its full place on demand. */
export interface SourceLabel {
  source: api.Source;
  /**
   * The end of its folder's path, such as `…/movies`, or its app's name, such as Radarr, with its
   * parent folder or its host when another Source would have the same name
   */
  name: string;
  /** Its folder's path or its app's URL */
  place: string;
}

/**
 * Returns the Sources by Media Type, folders before apps, each with its short name. `appNames`
 * gives each app's name, such as Radarr.
 */
export function sourceLabels(
  sources: readonly api.Source[],
  appNames: Record<api.ServarrAppKind, string>,
): SourceLabel[] {
  const sorted = sources.toSorted(
    (one, other) =>
      FILESYSTEM_MEDIA_TYPES.indexOf(one.media_type) -
        FILESYSTEM_MEDIA_TYPES.indexOf(other.media_type) ||
      SOURCE_TYPES.indexOf(one.type) - SOURCE_TYPES.indexOf(other.type),
  );
  const shortName = (source: api.Source) =>
    isServarrSource(source) ? appNames[source.type] : lastFolders(source.path, 1);
  const shortNames = sorted.map(source => shortName(source));

  return sorted.map(source => {
    const name = shortName(source);
    const isShared = shortNames.filter(each => each === name).length > 1;
    if (isServarrSource(source)) {
      return {source, name: isShared ? `${name} · ${host(source.url)}` : name, place: source.url};
    }
    return {source, name: isShared ? lastFolders(source.path, 2) : name, place: source.path};
  });
}

/**
 * Returns the end of a path, its last folders, such as `…/catalog/movies` for 2, or the whole path
 * when it has no more.
 */
function lastFolders(path: string, count: number): string {
  const folders = path.split('/').filter(folder => folder !== '');
  if (folders.length <= count) {
    return path;
  }
  return `…/${folders.slice(-count).join('/')}`;
}

/** Returns a URL's host and port, such as `localhost:7878`, or the URL when it isn't one. */
function host(url: string): string {
  return URL.canParse(url) ? new URL(url).host : url;
}

/** The failure of an import of a Source that already has one waiting or running. */
export class AlreadyImportingError extends Error {
  override readonly name = 'AlreadyImportingError';

  constructor() {
    super('an import for the Source waits or runs');
  }
}

/**
 * The failure of a connection to an app that isn't at the URL, that rejected the API key, or that
 * is older than WatchClub works with.
 */
export class ConnectionRefusedError extends Error {
  override readonly name = 'ConnectionRefusedError';

  constructor(override readonly cause: api.ConnectionError) {
    super(`the app refused the connection: ${cause.code}`);
  }
}

/** The failure of a save whose Filesystem Source has a folder that WatchClub can't read. */
export class InvalidFilesystemConfigurationError extends Error {
  override readonly name = 'InvalidFilesystemConfigurationError';

  constructor(override readonly cause: api.FolderError) {
    super(`the folder is invalid: ${cause.code}`);
  }
}

/**
 * The failure of a save whose Automation App Source Configuration has an error the Instance
 * Administrator can fix.
 */
export class InvalidServarrConfigurationError extends Error {
  override readonly name = 'InvalidServarrConfigurationError';

  constructor(override readonly cause: api.ServarrConfigurationError) {
    super(`the configuration is invalid: ${cause.part}`);
  }
}

/**
 * Tests the connection to an Automation App, for a new Source: returns its quality profiles and
 * root folders, and Chaptarr's metadata profiles, once the server checked that the app is at the
 * URL, takes the API key and is recent enough. Throws a `ConnectionRefusedError` when it isn't or
 * doesn't, and the API's error for other failures. Named apart from the API client's
 * `testNewSourceServarrConnection`, which doesn't turn its errors into these.
 */
export async function testAppConnection(
  connection: api.ServarrConnection,
): Promise<api.ServarrChoices> {
  const {data, error} = await api.testNewSourceServarrConnection({body: connection});
  if (data) {
    return data;
  }
  throwConnectionError(error);
}

/**
 * Tests the connection to the app of the Automation App Source with `id`, with the connection's API
 * key, or else the Source's saved one when it has none. Returns and throws like
 * `testAppConnection`.
 */
export async function testSourceAppConnection(
  id: api.SourceId,
  connection: api.ServarrSourceConnection,
): Promise<api.ServarrChoices> {
  const {data, error} = await api.testSavedSourceServarrConnection({path: {id}, body: connection});
  if (data) {
    return data;
  }
  throwConnectionError(error);
}

/**
 * Throws a `ConnectionRefusedError` when the app refused the connection, and the API's error for
 * other failures.
 */
function throwConnectionError(
  error:
    | api.TestNewSourceServarrConnectionError
    | api.TestSavedSourceServarrConnectionError
    | api.UnexpectedError,
): never {
  if (error instanceof api.UnexpectedError) {
    throw error;
  }
  switch (error.code) {
    case 'invalid_servarr_url':
    case 'invalid_api_key':
    case 'unsupported_servarr_version':
      throw new ConnectionRefusedError(error);
    case 'not_found':
    case 'invalid_request':
    case 'payload_too_large':
    case 'unsupported_media_type':
    case 'unauthorized':
    case 'forbidden':
    case 'internal_error':
      // The client turned it into an `ApiError`
      throw error;
  }
}

/** The Source Configuration to save, for the Source with `id`, or for a new one when there's none. */
interface SourceSave {
  configuration: api.SourceConfiguration;
  id?: api.SourceId;
}

/**
 * The mutation that creates a Source with the configuration, or gives it to the Source with `id`,
 * which keeps its type and Media Type, then refreshes the Sources. It throws an
 * `InvalidFilesystemConfigurationError` or an `InvalidServarrConfigurationError` when the
 * configuration is invalid, and the API's error for other failures.
 */
export const saveSourceMutation = mutationOptions({
  mutationFn: async ({configuration, id}: SourceSave, {client: queryClient}) => {
    const {data, error} =
      id === undefined
        ? await api.createSource({body: configuration})
        : await api.updateSource({path: {id}, body: configuration});
    if (data) {
      // Before answering, so that the Source shows once its form closes
      await queryClient.invalidateQueries({queryKey: sourcesQuery.queryKey});
      return data;
    }
    if (!(error instanceof api.UnexpectedError)) {
      if (error.code === 'invalid_filesystem_configuration') {
        throw new InvalidFilesystemConfigurationError(error.reason);
      }
      if (error.code === 'invalid_servarr_configuration') {
        throw new InvalidServarrConfigurationError(error.reason);
      }
    }
    throw error;
  },
});

/** The import to run for a Source: the Source, and which of its files it brings in. */
interface MediaImportStart {
  id: api.SourceId;
  scope: api.MediaImport['scope'];
}

/**
 * The mutation that runs an import for the Source, of the files in the scope, then refreshes the
 * Sources. It throws an `AlreadyImportingError` when an import for the Source already waits or
 * runs, and the API's error for other failures.
 */
export const mediaImportMutation = mutationOptions({
  mutationFn: async ({id, scope}: MediaImportStart, {client: queryClient}) => {
    const {error} = await api.queueMediaImport({path: {id}, body: {scope}});
    if (error) {
      if (!(error instanceof api.UnexpectedError) && error.code === 'already_importing') {
        throw new AlreadyImportingError();
      }
      throw error;
    }
    // The Source's card then says that an import waits or runs
    await queryClient.invalidateQueries({queryKey: sourcesQuery.queryKey});
  },
});

/**
 * The mutation that deletes a Source, then refreshes the Sources. Named apart from the API client's
 * `deleteSourceMutation`, which doesn't refresh them.
 */
export const sourceDeletionMutation = mutationOptions({
  mutationFn: async (id: api.SourceId, {client: queryClient}) => {
    await api.deleteSource({path: {id}, throwOnError: true});
    await queryClient.invalidateQueries({queryKey: sourcesQuery.queryKey});
  },
});
