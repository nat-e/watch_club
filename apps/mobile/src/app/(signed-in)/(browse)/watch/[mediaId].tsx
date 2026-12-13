import {router, useLocalSearchParams} from 'expo-router';
import {StatusBar} from 'expo-status-bar';
import {Player} from '@/components/playback/player';
import {useHiddenTabBar} from '@/tab-bar';

/** The Player's screen, which fills the screen: no header, no tab bar. */
export default function WatchScreen() {
  const {mediaId} = useLocalSearchParams<{mediaId: string}>();
  useHiddenTabBar();

  return (
    <>
      <StatusBar hidden />
      <Player
        mediaId={mediaId}
        onOpenMedia={id => {
          // Replaces the screen: Back then leaves the Player rather than walking the Episodes
          router.replace({pathname: '/watch/[mediaId]', params: {mediaId: id}});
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
