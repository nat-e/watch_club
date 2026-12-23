import {type PlayPress, usePlayPress} from '@watchclub/core/playback/versions';
import {router} from 'expo-router';
import type {ReactNode} from 'react';
import {toast} from 'sonner-native';

/**
 * Whatever plays a Media when pressed: `render` draws it, such as a button, a picture or an
 * Episode's row. A press opens the Player or, when the Media has several Versions, a sheet where the
 * User picks one first.
 */
export function PlayButton({
  mediaId,
  render,
}: {
  mediaId: string;
  render: (press: PlayPress) => ReactNode;
}) {
  const press = usePlayPress(mediaId, {
    openPlayer: mediaFileId => {
      router.push({pathname: '/watch/[mediaFileId]', params: {mediaFileId}});
    },
    chooseVersion: () => {
      router.push({pathname: '/choose-version/[mediaId]', params: {mediaId}});
    },
    onFailed: message => {
      toast.error(message);
    },
  });
  return render(press);
}
