import {usePlayerPlayback, useStreamRetry} from '@watchclub/core/playback/player';
import {usePositionReporter} from '@watchclub/core/watch-progress/position-reporter';
import {useEventListener} from 'expo';
import {useVideoPlayer, VideoView} from 'expo-video';
import {useEffect, useRef} from 'react';
import {useTranslation} from 'react-i18next';
import {ActivityIndicator, AppState, Text, View} from 'react-native';

/**
 * The Player, where a User watches a Media from where they stopped: the video with the phone's or the TV's own controls,
 * which hold its audio and subtitle menus. When an error stops it, it reloads the stream once from
 * where it stopped, then shows the error.
 */
export function Player({
  mediaId,
  onOpenMedia,
  onClose,
}: {
  mediaId: string;
  /** Opens another Media in the Player, such as the next TV Show Episode */
  onOpenMedia: (mediaId: string) => void;
  /** Leaves the Player, such as when the Media ends */
  onClose: () => void;
}) {
  const {t} = useTranslation('core');
  const playback = usePlayerPlayback(mediaId, {openMedia: onOpenMedia, close: onClose});

  if (playback.stream.status === 'ready') {
    return (
      // A new player for each Media File, which starts it on its own tracks
      <Stream
        key={playback.stream.mediaFileId}
        contentId={playback.stream.contentId}
        mediaFileId={playback.stream.mediaFileId}
        streamUrl={playback.stream.url}
        startAt={playback.stream.startAt}
        onEnded={playback.handleMediaFileEnded}
      />
    );
  }

  return (
    <View className="flex-1 items-center justify-center bg-black px-group">
      {playback.stream.status === 'failed' ? (
        <Text className="text-center text-sm text-white/70">{playback.stream.message}</Text>
      ) : (
        <ActivityIndicator color="white" accessibilityLabel={t($ => $.core.contents.loading)} />
      )}
    </View>
  );
}

/**
 * The video itself, which expo-video plays from the Media File's master playlist, and which saves
 * how far the User is.
 */
function Stream({
  contentId,
  mediaFileId,
  streamUrl,
  startAt,
  onEnded,
}: {
  contentId: string;
  mediaFileId: string;
  streamUrl: string;
  /** The second it starts at */
  startAt: number;
  onEnded: () => void;
}) {
  const retry = useStreamRetry(startAt);
  const reporter = usePositionReporter({contentId, mediaFileId, startAt});

  const player = useVideoPlayer(streamUrl, video => {
    // Says where the video is every second, which it only does when asked for an interval
    video.timeUpdateEventInterval = 1;
    video.currentTime = startAt;
    video.play();
  });

  useEventListener(player, 'statusChange', ({status}) => {
    if (status === 'error') {
      retry.handleError();
    }
  });

  // Android's player starts on the stream's default Audio Track but not on its default subtitles,
  // so the Player picks them itself, once per load of this stream (`Stream` remounts per Media
  // File, so `retry.count` identifies each load): what the User picks then stays, while a reload
  // starts on the default again
  const pickedSubtitlesForReload = useRef<number | null>(null);
  useEventListener(player, 'availableSubtitleTracksChange', ({availableSubtitleTracks}) => {
    if (pickedSubtitlesForReload.current === retry.count) {
      return;
    }
    pickedSubtitlesForReload.current = retry.count;
    player.subtitleTrack = availableSubtitleTracks.find(track => track.isDefault) ?? null;
  });

  useEventListener(player, 'timeUpdate', ({currentTime}) => {
    retry.handleProgress(currentTime);
    reporter.handleProgress(currentTime);
  });

  useEventListener(player, 'playingChange', ({isPlaying}) => {
    if (!isPlaying) {
      reporter.report();
    }
  });

  // The system can end a hidden app without telling it
  useEffect(() => {
    const subscription = AppState.addEventListener('change', state => {
      if (state !== 'active') {
        reporter.report();
      }
    });
    return () => {
      subscription.remove();
    };
  }, [reporter]);

  useEventListener(player, 'playToEnd', () => {
    // The last `timeUpdate` can come before the end
    reporter.handleEnded(player.duration);
    onEnded();
  });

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
      {retry.errorMessage !== null ? (
        <Text className="absolute inset-x-0 bottom-24 px-group text-center text-sm text-white">
          {retry.errorMessage}
        </Text>
      ) : null}
    </View>
  );
}
