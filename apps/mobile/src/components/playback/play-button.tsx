import {type PlayPress, usePlayPress} from '@watchclub/core/playback/versions';
import {router, useNavigation} from 'expo-router';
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
  const navigation = useNavigation();
  const press = usePlayPress(mediaId, {
    // Unless the User already left: the button's screen stays mounted behind the others, and nothing
    // opens over the one they moved to
    openPlayer: mediaFileId => {
      if (navigation.isFocused()) {
        router.push({pathname: '/watch/[mediaFileId]', params: {mediaFileId}});
      }
    },
    chooseVersion: pressedMediaId => {
      if (navigation.isFocused()) {
        router.push({pathname: '/choose-version/[mediaId]', params: {mediaId: pressedMediaId}});
      }
    },
    onFailed: message => {
      toast.error(message);
    },
  });
  return render(press);
}
