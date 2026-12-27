/** The Screen that this page is, for the User's other devices. */
import type {Screen} from '@watchclub/api';
import {createScreenId} from '@watchclub/core/playback-sessions/playback-session';
import type {TFunction} from 'i18next';
import {useEffect, useMemo, useState} from 'react';
import {useTranslation} from 'react-i18next';
import {parseBrowserName} from '@/lib/browser-name';

/** The key under which a tab keeps the ID while its Player is open */
const STORAGE_KEY = 'screenId';

/**
 * The page's ID, which stays the same from one Player to the next. A page that reloaded with its Player
 * open has the last one's: it's the same Screen, rather than a new one that finds itself playing.
 */
let screenId = readStoredId() ?? createScreenId();

/** Returns the Screen that this page is, for a Player to play on until it unmounts. */
export function useThisScreen(): Screen {
  const {t} = useTranslation('core');
  const name = thisBrowserName(t);
  // The same for this Player, even once the page has another one
  const [id] = useState(screenId);

  useEffect(() => {
    storeId(id);
    return () => {
      storeId(null);
    };
  }, [id]);

  return useMemo(() => ({id, kind: 'browser', name}), [id, name]);
}

/**
 * Gives the page another ID, for the next Player, or once it reloads. Call it once this one lost the
 * Playback Session: a duplicated tab has the same ID, and it may be the one that has it now.
 */
export function renewScreenId(): void {
  screenId = createScreenId();
  storeId(screenId);
}

/** Returns the name of this browser on the Remote, such as "Chrome on Mac". */
function thisBrowserName(t: TFunction<'core'>): string {
  const {browser, system} = parseBrowserName(navigator.userAgent, navigator.maxTouchPoints > 1);
  const browserName = browser ?? t($ => $.core.remote.unknownBrowser);
  return system === null
    ? browserName
    : t($ => $.core.remote.browserOnSystem, {browser: browserName, system});
}

/** Returns the stored ID, or null without one, or in a browser that blocks the page's storage. */
function readStoredId(): string | null {
  try {
    return sessionStorage.getItem(STORAGE_KEY);
  } catch {
    return null;
  }
}

/** Stores the ID, or forgets it. A browser can block the page's storage: a reload is then a new Screen. */
function storeId(screenId: string | null): void {
  try {
    if (screenId === null) {
      sessionStorage.removeItem(STORAGE_KEY);
    } else {
      sessionStorage.setItem(STORAGE_KEY, screenId);
    }
  } catch {
    // Nothing else depends on it
  }
}
