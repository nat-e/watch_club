import {type DownloadPress, useDownloadPress} from '@watchclub/core/library/downloads';
import {router, useNavigation} from 'expo-router';
import type {ReactNode} from 'react';
import {Platform} from 'react-native';
import {toast} from 'sonner-native';
import {useOpenDownload} from '@/open-download';

interface DownloadButtonProps {
  mediaId: string;
  render: (press: DownloadPress) => ReactNode;
}

/**
 * Whatever downloads a video when pressed: `render` draws it, such as a round action or an icon. A
 * press downloads its file in the phone's browser or, when the Media has several, opens a sheet that
 * lists them. A TV shows nothing: it has no browser to download with.
 */
export function DownloadButton(props: DownloadButtonProps) {
  if (Platform.isTV) {
    return null;
  }
  return <PhoneDownloadButton {...props} />;
}

/** The `DownloadButton` of a device with a browser. */
function PhoneDownloadButton({mediaId, render}: DownloadButtonProps) {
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
