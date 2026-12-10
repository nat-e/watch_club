/**
 * The Changes stream on the device: the app follows it while a User is signed in and the app is in
 * front of them, so that what they look at reloads on its own.
 */
import {useQueryClient} from '@tanstack/react-query';
import {listenToChanges} from '@watchclub/core/changes';
import type {FetchLike} from 'eventsource';
import {fetch as streamingFetch} from 'expo/fetch';
import {useEffect, useState} from 'react';
import {AppState} from 'react-native';
import {useSession, useSessionStore} from '@/session';

installMessageEvent();

/**
 * Follows the stream of Changes while the app is in the foreground, and stops it when the User
 * leaves the app or signs out. Coming back opens it again, which reloads the screens.
 */
export function useChangesStream(): void {
  const queryClient = useQueryClient();
  const sessionStore = useSessionStore();
  const {session, user} = useSession();
  const {instanceUrl} = session;
  const isSignedIn = user !== null;
  const isInForeground = useIsInForeground();

  useEffect(() => {
    const token = sessionStore.getToken();
    if (!isSignedIn || !isInForeground || instanceUrl === null || token === null) {
      return;
    }
    return listenToChanges(queryClient, instanceUrl, fetchWithToken(token));
  }, [isSignedIn, isInForeground, instanceUrl, queryClient, sessionStore]);
}

/** Returns whether the app is the one the User sees, and renders again when that changes. */
function useIsInForeground(): boolean {
  const [isInForeground, setIsInForeground] = useState(() => AppState.currentState === 'active');
  useEffect(() => {
    const subscription = AppState.addEventListener('change', state => {
      setIsInForeground(state === 'active');
    });
    return () => {
      subscription.remove();
    };
  }, []);
  return isInForeground;
}

/**
 * Returns the fetch that opens the stream: Expo's, which reads the answer as it arrives, with the
 * session token. React Native's own fetch holds the whole answer until it ends.
 */
function fetchWithToken(token: string): FetchLike {
  return (url, init) =>
    streamingFetch(url, {
      ...init,
      // biome-ignore lint/style/useNamingConvention: HTTP header names are capitalized
      headers: {...init.headers, Authorization: `Bearer ${token}`},
    });
}

/**
 * Gives React Native the `MessageEvent` the stream client builds for every event it reads, which
 * only carries the event's data.
 */
function installMessageEvent(): void {
  if ('MessageEvent' in globalThis) {
    return;
  }
  class MessageEvent extends Event {
    readonly data: unknown;
    readonly lastEventId: string;
    readonly origin: string;

    constructor(type: string, options: {data?: unknown; lastEventId?: string; origin?: string}) {
      super(type);
      this.data = options.data;
      this.lastEventId = options.lastEventId ?? '';
      this.origin = options.origin ?? '';
    }
  }
  // biome-ignore lint/style/useNamingConvention: the global the stream client reads is MessageEvent
  Object.assign(globalThis, {MessageEvent});
}
