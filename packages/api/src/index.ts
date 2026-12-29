/**
 * The client of WatchClub's API, generated from the OpenAPI document of `apps/server`. Run
 * `pnpm generate` after changing the API.
 */
import {client} from './generated/client.gen';

export * from './generated';
export * from './generated/@tanstack/react-query.gen';
export type {Auth} from './generated/client';
export {client};

declare module './generated/core/types.gen' {
  /** The settings of a request that this client passes on to its interceptors. */
  interface ClientMeta {
    /**
     * The longest wait for the answer, in milliseconds, for a request that takes longer than most. Only
     * the mobile app limits its requests
     */
    timeoutMs?: number;
  }

  // The generated client gives its interceptors the `meta` of a request, but leaves it out of their
  // type
  interface Config {
    meta?: ClientMeta;
  }
}

/**
 * Returns the URL that opens an API path, such as a stream's, without this client: a whole URL in the
 * mobile app, whose players, pictures and links need one, and the path itself in the web app, which is
 * on the API's origin.
 */
export function apiUrl(path: string): string {
  const instanceUrl = client.getConfig().baseUrl;
  return instanceUrl === undefined ? path : new URL(path, instanceUrl).toString();
}

/** The body of every error the API sends: a code that says which failure it is, and a message. */
interface ErrorBody {
  code: string;
  message: string;
}

/**
 * An error the API sent. It holds the body's code, message and details, such as the errors in each
 * field, so it matches the error type of the request that failed.
 */
export class ApiError extends Error {
  override readonly name = 'ApiError';
  readonly code: string;

  constructor(body: ErrorBody) {
    super(body.message);
    this.code = body.code;
    Object.assign(this, body);
  }
}

/** A failure the API didn't describe, such as a network error or a proxy's error page. */
export class UnexpectedError extends Error {
  override readonly name = 'UnexpectedError';

  constructor(
    options: ErrorOptions,
    readonly status?: number,
  ) {
    super(status === undefined ? 'The API sent no answer' : `The API answered ${status}`, options);
  }
}

/** Returns whether `error` is the API's error with this code, such as `unauthorized`. */
export function hasCode<Code extends string>(
  error: unknown,
  code: Code,
): error is ApiError & {code: Code} {
  return error instanceof ApiError && error.code === code;
}

/**
 * Returns whether `error` is a request to the API that failed, rather than a bug in the app: the
 * server reports its own failures, and the network causes the others.
 */
export function isRequestFailure(error: unknown): error is ApiError | UnexpectedError {
  return error instanceof ApiError || error instanceof UnexpectedError;
}

function isErrorBody(value: unknown): value is ErrorBody {
  return (
    typeof value === 'object' &&
    value !== null &&
    'code' in value &&
    typeof value.code === 'string' &&
    'message' in value &&
    typeof value.message === 'string'
  );
}

// The generated client throws the API's error body, which each request's error type describes.
// Other failures don't match that type, so they become an `UnexpectedError`
client.interceptors.error.use((error, response) =>
  isErrorBody(error) ? new ApiError(error) : new UnexpectedError({cause: error}, response?.status),
);
