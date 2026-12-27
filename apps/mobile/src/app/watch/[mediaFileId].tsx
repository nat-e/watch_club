import {parsePosition} from '@watchclub/core/playback/player';
import {router, useLocalSearchParams, useNavigation} from 'expo-router';
import {StatusBar} from 'expo-status-bar';
import {Player} from '@/components/playback/player';
import {goBackOrHome} from '@/navigation';

/**
 * The Player's screen, which opens over any tab and fills the screen. `t` is the second to start at,
 * rather than where the User stopped, as on the web. With `takeOver`, it plays here even when another
 * Screen is connected, as Watch here does.
 */
export default function WatchScreen() {
  const {
    mediaFileId,
    t: startAt,
    takeOver,
  } = useLocalSearchParams<{
    mediaFileId: string;
    t?: string;
    takeOver?: 'true';
  }>();

  const navigation = useNavigation();

  return (
    <>
      <StatusBar hidden />
      <Player
        mediaFileId={mediaFileId}
        startAt={parsePosition(startAt)}
        takesOver={takeOver === 'true'}
        onOpenMediaFile={id => {
          // On the same screen, so that it's still the same Player, and Back leaves it rather than
          // walk the Episodes. Without the other parameters, which are for the last one
          router.setParams({mediaFileId: id, t: undefined, takeOver: undefined});
        }}
        onClose={() => {
          if (navigation.isFocused()) {
            goBackOrHome();
          } else {
            // The User stopped it from the Remote, with Report a problem open over it
            router.dismissTo('/');
          }
        }}
      />
    </>
  );
}
