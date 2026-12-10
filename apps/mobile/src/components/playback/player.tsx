import {usePlayerPlayback} from '@watchclub/core/playback/player';
import {useEventListener} from 'expo';
import {useVideoPlayer, VideoView} from 'expo-video';
import {useEffect, useRef, useState} from 'react';
import {ActivityIndicator, Text, View} from 'react-native';

/**
 * The Player, where a User watches a Media: the video with the phone's or the TV's own controls,
 * which hold its audio menu. When an error stops it, it reloads the stream once from where it
 * stopped, then shows the error.
 */
export function Player({
  mediaId,
  onClose,
  onOpenMedia,
}: {
  mediaId: string;
  /** Leaves the Player, such as when the Media ends */
  onClose: () => void;
  /** Opens another Media, such as the next TV Show Episode */
  onOpenMedia: (mediaId: string) => void;
}) {
  const playback = usePlayerPlayback(mediaId, {openMedia: onOpenMedia, close: onClose});

  if (playback.streamUrl === undefined) {
    return (
      <View className="flex-1 items-center justify-center bg-black px-group">
        {playback.status === 'failed' ? (
          <Text className="text-center text-sm text-white/70">{playback.errorMessage}</Text>
        ) : (
          <ActivityIndicator color="white" />
        )}
      </View>
    );
  }

  return (
    <Stream
      streamUrl={playback.streamUrl}
      errorMessage={playback.errorMessage}
      onEnded={playback.handleMediaFileEnded}
    />
  );
}

/** The video itself, which expo-video plays from the Media File's master playlist. */
function Stream({
  streamUrl,
  errorMessage,
  onEnded,
}: {
  streamUrl: string;
  errorMessage: string;
  onEnded: () => void;
}) {
  const [hasFailed, setHasFailed] = useState(false);
  // A reload plays the stream again from where it stopped, which an error gets one of
  const hasReloaded = useRef(false);
  const stoppedAt = useRef(0);

  const player = useVideoPlayer(streamUrl, video => {
    video.play();
  });

  useEventListener(player, 'statusChange', ({status, error}) => {
    if (status !== 'error') {
      return;
    }
    if (hasReloaded.current) {
      setHasFailed(true);
      return;
    }
    hasReloaded.current = true;
    stoppedAt.current = player.currentTime;
    player.replaceAsync(streamUrl).then(
      () => {
        player.currentTime = stoppedAt.current;
        player.play();
      },
      () => setHasFailed(true),
    );
    console.warn('the Player reloads the stream', error?.message);
  });

  useEventListener(player, 'playToEnd', onEnded);

  useEffect(() => {
    // The audio and subtitle menus only hold the tracks the stream names, which it loads first
    player.audioMixingMode = 'auto';
  }, [player]);

  return (
    <View className="flex-1 bg-black">
      <VideoView
        player={player}
        style={{flex: 1}}
        nativeControls
        allowsPictureInPicture={false}
        contentFit="contain"
      />
      {hasFailed && (
        <Text className="absolute inset-x-0 bottom-24 px-group text-center text-sm text-white">
          {errorMessage}
        </Text>
      )}
    </View>
  );
}
