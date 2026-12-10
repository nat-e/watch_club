import {usePlayerPlayback, useStreamRetry} from '@watchclub/core/playback/player';
import {useEventListener} from 'expo';
import {useVideoPlayer, VideoView} from 'expo-video';
import {useEffect} from 'react';
import {useTranslation} from 'react-i18next';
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

  if (playback.stream.status === 'ready') {
    return <Stream streamUrl={playback.stream.url} onEnded={playback.handleMediaFileEnded} />;
  }

  return (
    <View className="flex-1 items-center justify-center bg-black px-group">
      {playback.stream.status === 'failed' ? (
        <Text className="text-center text-sm text-white/70">{playback.stream.message}</Text>
      ) : (
        <ActivityIndicator color="white" />
      )}
    </View>
  );
}

/** The video itself, which expo-video plays from the Media File's master playlist. */
function Stream({streamUrl, onEnded}: {streamUrl: string; onEnded: () => void}) {
  const {t} = useTranslation('core');
  const retry = useStreamRetry();

  const player = useVideoPlayer(streamUrl, video => {
    // Says where the video is every second, which it only does when asked for an interval
    video.timeUpdateEventInterval = 1;
    video.play();
  });

  useEventListener(player, 'statusChange', ({status}) => {
    if (status === 'error') {
      retry.handleError();
    }
  });

  useEventListener(player, 'timeUpdate', ({currentTime}) => {
    retry.handleProgress(currentTime);
  });

  useEventListener(player, 'playToEnd', onEnded);

  // A reload plays the stream again from where it stopped, which an error gets one of
  useEffect(() => {
    if (retry.count === 0) {
      return;
    }
    player.replaceAsync(streamUrl).then(() => {
      player.currentTime = retry.resumeAt;
      player.play();
    }, retry.handleError);
  }, [player, streamUrl, retry.count, retry.resumeAt, retry.handleError]);

  return (
    <View className="flex-1 bg-black">
      <VideoView
        player={player}
        style={{flex: 1}}
        nativeControls
        allowsPictureInPicture={false}
        contentFit="contain"
      />
      {retry.hasFailed ? (
        <Text className="absolute inset-x-0 bottom-24 px-group text-center text-sm text-white">
          {t($ => $.core.player.playFailed)}
        </Text>
      ) : null}
    </View>
  );
}
