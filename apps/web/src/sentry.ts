/**
 * Reports the web app's errors to the Sentry project the host names with `SENTRY_WEB_DSN`. The app
 * only downloads the Sentry SDK then.
 */
import type {ErrorEvent} from '@sentry/react';
import type {QueryClient} from '@tanstack/react-query';
import {getInstanceOptions, isRequestFailure} from '@watchclub/api';
import type {ErrorInfo} from 'react';

/** Reports an error with React's details on it, once Sentry has started. */
let captureReactException: ((error: unknown, errorInfo: ErrorInfo) => void) | undefined;

/** Starts Sentry if the Instance names a DSN. Errors before then only reach the console. */
export async function startSentry(queryClient: QueryClient): Promise<void> {
  const instance = await queryClient.fetchQuery(getInstanceOptions());
  if (instance.web_sentry_dsn === null) {
    return;
  }
  // Only what the app uses, so the bundler leaves the rest of the SDK out
  const {init, captureReactException: capture} = await import('@sentry/react');
  init({
    dsn: instance.web_sentry_dsn,
    release: `watch_club@${instance.version}`,
    // The server's, so that Sentry shows a deployment's reports together
    environment: instance.sentry_environment,
    dataCollection: {
      // Keeps the User's IP address from Sentry, which would store it otherwise
      userInfo: false,
      // Keeps query strings out of the reports' URLs, where a secret can be, such as an
      // Invitation's code
      urlQueryParams: false,
    },
    beforeSend: (event, hint) =>
      isRequestFailure(hint.originalException) ? null : withoutFragments(event),
  });
  captureReactException = capture;
}

/** The details of a breadcrumb that are addresses */
const ADDRESS_KEYS = ['from', 'to', 'url'];

/**
 * Returns the event without what's after the `#` of its addresses, where the token of an App Sign-In
 * Link is: Sentry's `urlQueryParams` only leaves query strings out.
 */
function withoutFragments(event: ErrorEvent): ErrorEvent {
  if (event.request?.url !== undefined) {
    event.request.url = withoutFragment(event.request.url);
  }
  // The pages that the User went from and to
  for (const {data = {}} of event.breadcrumbs ?? []) {
    for (const key of ADDRESS_KEYS) {
      if (typeof data[key] === 'string') {
        data[key] = withoutFragment(data[key]);
      }
    }
  }
  // The page's address stands for the script of an error that has none
  for (const {stacktrace} of event.exception?.values ?? []) {
    for (const frame of stacktrace?.frames ?? []) {
      if (frame.filename !== undefined) {
        frame.filename = withoutFragment(frame.filename);
      }
    }
  }
  return event;
}

/** Returns the address up to its `#`. */
function withoutFragment(address: string): string {
  const [beforeFragment = ''] = address.split('#', 1);
  return beforeFragment;
}

/**
 * Logs an error that React caught, or couldn't, and reports it to Sentry once it has started. Pass
 * it to `createRoot`'s callbacks, which replace React's own logging.
 */
export function reportReactError(error: unknown, errorInfo: ErrorInfo) {
  console.error(error);
  captureReactException?.(error, errorInfo);
}
