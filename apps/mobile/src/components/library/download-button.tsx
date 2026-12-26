import {type DownloadPress, useDownloadPress} from '@watchclub/core/library/downloads';
import {router, useNavigation} from 'expo-router';
import type {ReactNode} from 'react';
import {useTranslation} from 'react-i18next';
import {Linking, Platform} from 'react-native';
import {toast} from 'sonner-native';

/** Whether the device can save files: a TV has no browser to download them with. */
export const CAN_DOWNLOAD = !Platform.isTV;

/**
 * Whatever downloads a Media when pressed: `render` draws it, such as a round action or an icon. A
 * press downloads its file in the phone's browser or, when the Media has several, opens a sheet that
 * lists them. Only show it when `CAN_DOWNLOAD`.
 */
export function DownloadButton({
  mediaId,
  render,
}: {
  mediaId: string;
  render: (press: DownloadPress) => ReactNode;
}) {
  const navigation = useNavigation();
  const openDownload = useOpenDownload();
  const press = useDownloadPress(mediaId, {
    // Unless the User already left: the button's screen stays mounted behind the others, and nothing
    // opens over the one they moved to
    startDownload: url => {
      if (navigation.isFocused()) {
        openDownload(url);
      }
    },
    chooseFile: pressedMediaId => {
      if (navigation.isFocused()) {
        router.push({pathname: '/choose-download/[mediaId]', params: {mediaId: pressedMediaId}});
      }
    },
    onFailed: message => {
      toast.error(message);
    },
  });
  return render(press);
}

/**
 * Returns the function that opens a download's URL in the phone's browser, which downloads it in the
 * background, or shows a toast when no app opens it.
 */
export function useOpenDownload(): (url: string) => void {
  const {t} = useTranslation('core');
  return url => {
    Linking.openURL(url).catch(() => {
      toast.error(t($ => $.core.downloads.failed));
    });
  };
}
