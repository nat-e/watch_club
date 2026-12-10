import {router, Stack, useLocalSearchParams} from 'expo-router';
import {StatusBar} from 'expo-status-bar';
import {Player} from '@/components/playback/player';
import {useHiddenTabBar} from '@/tab-bar';

/** The Player's screen, which fills the screen: no header, no tab bar. */
export default function WatchScreen() {
  const {mediaId} = useLocalSearchParams<{mediaId: string}>();
  useHiddenTabBar();

  return (
    <>
      <Stack.Screen options={{headerShown: false}} />
      <StatusBar hidden />
      <Player
        mediaId={mediaId}
        onClose={() => {
          if (router.canGoBack()) {
            router.back();
          } else {
            router.replace('/');
          }
        }}
        onOpenMedia={nextMediaId =>
          router.replace({pathname: '/watch/[mediaId]', params: {mediaId: nextMediaId}})
        }
      />
    </>
  );
}
