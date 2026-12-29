/**
 * The update that the app offers when it's older than its Instance: a message that the User can put off,
 * and what the Update row of You shows.
 */
import {useSuspenseQuery} from '@tanstack/react-query';
import {getInstanceOptions} from '@watchclub/api';
import {availableAppUpdate} from '@watchclub/core/mobile-app/mobile-app';
import constants from 'expo-constants';
import {useIsFocused} from 'expo-router';
import * as secureStore from 'expo-secure-store';
import {useEffect, useEffectEvent} from 'react';
import {useTranslation} from 'react-i18next';
import {Alert, Platform} from 'react-native';
import {useOpenDownload} from '@/open-download';

/** The version whose message the User last put off, on this device */
const PUT_OFF_VERSION_KEY = 'put-off-update-version';

/**
 * The version whose message this run of the app already dealt with. Kept here, as the signed-in screens
 * can close and open again while the app runs.
 */
let handledVersion: string | null = null;

/** The app in the version of its Instance, which is later than this one. */
interface AppUpdate {
  version: string;
  /** Gets the update, for the User to install */
  open: () => void;
}

/**
 * Returns the update to offer, or null when the app is as recent as its Instance or can't be updated. The
 * Instance is asked again each time the app comes back to the foreground.
 */
export function useAppUpdate(): AppUpdate | null {
  const {data: instance} = useSuspenseQuery(getInstanceOptions());
  const openDownload = useOpenDownload();
  // The released app can't install over a development build, whose key differs, nor on a TV
  if (__DEV__ || Platform.isTV) {
    return null;
  }

  const update = availableAppUpdate(
    Platform.OS === 'android' ? 'android' : 'ios',
    constants.expoConfig?.version ?? '',
    instance.version,
  );
  return (
    update && {
      version: update.version,
      open: () => {
        openDownload(update.downloadUrl);
      },
    }
  );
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
  const version = update?.version ?? null;

  const showMessage = useEffectEvent(() => {
    if (update === null) {
      return;
    }
    const {version} = update;
    Alert.alert(
      t($ => $.mobile.update.title),
      Platform.OS === 'android'
        ? t($ => $.mobile.update.description, {context: 'android', version})
        : t($ => $.mobile.update.description, {context: 'ios', version}),
      [
        {
          text: t($ => $.mobile.update.later),
          style: 'cancel',
          onPress: () => {
            // When it fails, the message only comes back once the app restarts
            secureStore.setItemAsync(PUT_OFF_VERSION_KEY, version).catch(() => undefined);
          },
        },
        {text: t($ => $.mobile.update.update), onPress: update.open},
      ],
    );
  });

  useEffect(() => {
    if (version === null || !isFocused || handledVersion === version) {
      return;
    }
    handledVersion = version;

    if (readPutOffVersion() !== version) {
      showMessage();
    }
  }, [version, isFocused]);
}

/** Returns the version whose message the User last put off, or null when there's none to read. */
function readPutOffVersion(): string | null {
  try {
    return secureStore.getItem(PUT_OFF_VERSION_KEY);
  } catch {
    return null;
  }
}
