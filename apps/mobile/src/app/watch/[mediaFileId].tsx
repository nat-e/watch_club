import {parsePosition} from '@watchclub/core/playback/player';
import {router, useLocalSearchParams} from 'expo-router';
import {StatusBar} from 'expo-status-bar';
import {Player} from '@/components/playback/player';
import {goBackOrHome} from '@/navigation';

/**
 * The Player's screen, which opens over any tab and fills the screen. `t` is the second to start at,
 * rather than where the User stopped, as on the web.
 */
export default function WatchScreen() {
  const {mediaFileId, t: startAt} = useLocalSearchParams<{mediaFileId: string; t?: string}>();

  return (
    <>
      <StatusBar hidden />
      <Player
        mediaFileId={mediaFileId}
        startAt={parsePosition(startAt)}
        onOpenMediaFile={id => {
          // On the same screen, so that it's still the same Player, and Back leaves it rather than
          // walk the Episodes. Without `t`, which is a second of the last one
          router.setParams({mediaFileId: id, t: undefined});
        }}
        onClose={goBackOrHome}
      />
    </>
  );
}
