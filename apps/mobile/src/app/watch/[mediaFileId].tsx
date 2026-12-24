import {router, useLocalSearchParams} from 'expo-router';
import {StatusBar} from 'expo-status-bar';
import {Player} from '@/components/playback/player';
import {goBackOrHome} from '@/navigation';

/** The Player's screen, which opens over any tab and fills the screen. */
export default function WatchScreen() {
  const {mediaFileId} = useLocalSearchParams<{mediaFileId: string}>();

  return (
    <>
      <StatusBar hidden />
      <Player
        mediaFileId={mediaFileId}
        onOpenMediaFile={id => {
          // On the same screen, so that it's still the same Player, and Back leaves it rather than
          // walk the Episodes
          router.setParams({mediaFileId: id});
        }}
        onClose={goBackOrHome}
      />
    </>
  );
}
