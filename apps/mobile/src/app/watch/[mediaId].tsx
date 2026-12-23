import {router, useLocalSearchParams} from 'expo-router';
import {StatusBar} from 'expo-status-bar';
import {Player} from '@/components/playback/player';

/** The Player's screen, which opens over any tab and fills the screen. */
export default function WatchScreen() {
  const {mediaId} = useLocalSearchParams<{mediaId: string}>();

  return (
    <>
      <StatusBar hidden />
      <Player
        mediaId={mediaId}
        onOpenMedia={id => {
          // On the same screen, so that it's still the same Player, and Back leaves it rather than
          // walk the Episodes
          router.setParams({mediaId: id});
        }}
        onClose={() => {
          if (router.canGoBack()) {
            router.back();
          } else {
            router.replace('/');
          }
        }}
      />
    </>
  );
}
