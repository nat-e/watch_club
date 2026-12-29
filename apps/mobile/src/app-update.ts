/**
 * The update that the app offers when it's older than its Instance: a message that the User can put off,
 * and what the Update row of You shows.
 */
import {useSuspenseQuery} from '@tanstack/react-query';
import {getInstanceOptions} from '@watchclub/api';
import {appDownloadUrl} from '@watchclub/core/mobile-app/app-links';
import {isAppUpdateAvailable} from '@watchclub/core/mobile-app/app-update';
import constants from 'expo-constants';
import {useIsFocused} from 'expo-router';
import * as secureStore from 'expo-secure-store';
import {useEffect, useRef} from 'react';
import {useTranslation} from 'react-i18next';
import {Alert, Platform} from 'react-native';
import {useOpenDownload} from '@/components/library/download-button';

/** The version whose message the User last put off, on this device */
const PUT_OFF_VERSION_KEY = 'put-off-update-version';

/** The app in the version of its Instance, which is later than this one. */
interface AppUpdate {
  version: string;
  downloadUrl: string;
}

/**
 * Returns the update to offer, or null when the app is as recent as its Instance or can't be updated. The
 * Instance is asked again each time the app comes back to the foreground.
 */
export function useAppUpdate(): AppUpdate | null {
  const {data: instance} = useSuspenseQuery(getInstanceOptions());
  // The released app can't install over a development build, whose key differs, nor on a TV
  if (__DEV__ || Platform.isTV) {
    return null;
  }

  const {version} = instance;
  const downloadUrl = appDownloadUrl(Platform.OS === 'android' ? 'android' : 'ios', version);
  const appVersion = constants.expoConfig?.version ?? '';
  return downloadUrl !== null && isAppUpdateAvailable(appVersion, version)
    ? {version, downloadUrl}
    : null;
}

/**
 * Shows the update message once for each version of the Instance, while the screen that calls it has focus,
 * so never over the Player. Later hides it for good, and Update until the app restarts, as the User may
 * not install what they downloaded.
 */
export function useAppUpdateMessage(): void {
  const {t} = useTranslation('mobile');
  const update = useAppUpdate();
  const isFocused = useIsFocused();
  const openDownload = useOpenDownload();
  const shownVersion = useRef<string>(null);

  useEffect(() => {
    if (update === null || !isFocused || shownVersion.current === update.version) {
      return;
    }
    shownVersion.current = update.version;
    if (readPutOffVersion() === update.version) {
      return;
    }

    Alert.alert(
      t($ => $.mobile.update.title),
      t($ => $.mobile.update.description, {version: update.version}),
      [
        {
          text: t($ => $.mobile.update.later),
          style: 'cancel',
          onPress: () => {
            // When it fails, the message only comes back once the app restarts
            secureStore.setItemAsync(PUT_OFF_VERSION_KEY, update.version).catch(() => undefined);
          },
        },
        {
          text: t($ => $.mobile.update.update),
          onPress: () => {
            openDownload(update.downloadUrl);
          },
        },
      ],
    );
  }, [update, isFocused, openDownload, t]);
}

/** Returns the version whose message the User last put off, or null when there's none to read. */
function readPutOffVersion(): string | null {
  try {
    return secureStore.getItem(PUT_OFF_VERSION_KEY);
  } catch {
    return null;
  }
}
