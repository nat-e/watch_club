import {Button} from '@expo/ui';
import type {PlayingTracks, ProblemCategory} from '@watchclub/api';
import {hasForcedSubtitles} from '@watchclub/core/playback/forced-subtitles';
import {useAutomaticNext} from '@watchclub/core/playback/next-countdown';
import {
  type PlaybackMove,
  type ReadyStream,
  usePlayerPlayback,
  useStreamPlayback,
} from '@watchclub/core/playback/player';
import {type CastingPlayer, useCasting} from '@watchclub/core/playback-sessions/casting';
import {NOTHING_SHOWN, type ShownChoices} from '@watchclub/core/problem-reports/problem-reports';
import {useEventListener} from 'expo';
import {Redirect, router} from 'expo-router';
import {
  type SubtitleTrack,
  useVideoPlayer,
  type VideoPlayer,
  type VideoPlayerStatus,
  VideoView,
} from 'expo-video';
import type {TFunction} from 'i18next';
import {useEffect, useEffectEvent, useRef, useState} from 'react';
import {useTranslation} from 'react-i18next';
import {ActivityIndicator, AppState, Platform, Text, View} from 'react-native';
import {toast} from 'sonner-native';
import {Host} from '@/components/host';
import {StatusScreen} from '@/components/layouts/status-screen';
import {PlayerControls, PlayerCover} from '@/components/playback/player-controls';
import {
  playingTrackNames,
  playingTracksOfLoad,
  subtitlesToSwitchTo,
  type VideoTracks,
} from '@/components/playback/tracks';
import {NATIVE_CAST_SENDER} from '@/components/playback-sessions/cast-sender';
import {deviceDescription} from '@/components/problem-reports/device-description';
import {openReportProblem} from '@/components/problem-reports/report-problem-route';
import {useAnnouncement} from '@/components/text';

/**
 * The Player, where a User watches a Media File from where they stopped: the video under our
 * own controls on a phone, and the system's on a TV. When an error stops it, it reloads the stream
 * once from where it stopped, then shows the error. Once the User plays in
 * another Player, it stops and says so. It opens the Remote once they cast to a TV, or when they're
 * already on one.
 */
export function Player({
  mediaFileId,
  startAt,
  onOpenMediaFile,
  onClose,
}: {
  mediaFileId: string;
  /** The second to start at, rather than where the User stopped */
  startAt?: number;
  /** Opens another Media File in the Player, such as the next TV Show Episode's */
  onOpenMediaFile: (mediaFileId: string) => void;
  /** Leaves the Player, such as when nothing follows the video */
  onClose: () => void;
}) {
  const {t} = useTranslation('core');
  const playback = usePlayerPlayback(
    mediaFileId,
    {openMediaFile: onOpenMediaFile, close: onClose},
    startAt,
  );

  if (playback.status === 'ready') {
    return (
      // A new player for each stream, which starts it on its own tracks
      <Stream
        key={playback.stream.url}
        stream={playback.stream}
        title={playback.title}
        subtitle={playback.subtitle}
        previous={playback.previous}
        next={playback.next}
        onClose={onClose}
        onEnded={playback.handleMediaFileEnded}
      />
    );
  }

  if (playback.status === 'playingElsewhere') {
    return <PlayingElsewhere />;
  }

  if (playback.status === 'onTv') {
    // Replaces the Player's screen: Back would play here again
    return <Redirect href="/remote" />;
  }

  return (
    <PlayerCover onClose={onClose}>
      {playback.status === 'failed' ? (
        <Text className="text-center text-sm text-white/70">{playback.message}</Text>
      ) : (
        <ActivityIndicator color="white" accessibilityLabel={t($ => $.core.contents.loading)} />
      )}
    </PlayerCover>
  );
}

/** The screen in place of the video once the User plays in another Player, with a way back home. */
function PlayingElsewhere() {
  const {t} = useTranslation('core');

  return (
    <StatusScreen
      title={t($ => $.core.player.playingElsewhere)}
      description={t($ => $.core.player.playingElsewhereDescription)}
      actions={[
        {
          label: t($ => $.core.player.backHome),
          onPress: () => {
            // Goes back to the tabs under the Player, rather than opening them over it
            router.dismissTo('/');
          },
        },
      ]}
    />
  );
}

/**
 * The video itself, which expo-video plays from the Media File's master playlist, and which saves
 * how far the User is, casts to a TV, and reports a problem.
 */
function Stream({
  stream,
  title,
  subtitle,
  previous,
  next,
  onClose,
  onEnded,
}: {
  stream: ReadyStream;
  title: string;
  subtitle: string | null;
  previous?: PlaybackMove;
  next?: PlaybackMove;
  onClose: () => void;
  onEnded: () => void;
}) {
  const player = useVideoPlayer(stream.url, video => {
    // Says where the video is every second, which it only does when asked for an interval
    video.timeUpdateEventInterval = 1;
  });
  // The last load of this stream whose subtitles the Player picked, by its `reloadCount`
  const pickedSubtitlesForReload = useRef<number | null>(null);
  // The subtitles the Player picked, until its player says that they show: the iPhone's takes a moment
  const pickedSubtitles = useRef<SubtitleTrack | null>(null);
  const {
    reloadCount,
    startAt,
    errorMessage,
    position,
    handleTimeUpdate,
    savePosition,
    handleError,
  } = useStreamPlayback(stream, (): PlayingTracks | null =>
    playingTracksOfLoad(stream, player, {
      reloadCount,
      pickedReload: pickedSubtitlesForReload.current,
    }),
  );
  const {t} = useTranslation('core');
  // Here rather than in the prompt, so that Cancel survives a reload and a cast that fails
  const automaticNext = useAutomaticNext({
    next,
    handleMediaFileEnded: onEnded,
    handleTimeUpdate,
    savePosition,
  });
  // Whether the video stays on its last picture, as the User canceled what comes next
  const [hasEnded, setHasEnded] = useState(false);
  // The position the controls show, every second
  const [positionSeconds, setPositionSeconds] = useState(startAt);

  // The second the Player moved the video to, until it's there: it can first say where it still is
  const movingTo = useRef<number | null>(null);

  // Each load starts once the video is ready: on Android, a jump while the video decoder starts can
  // leave a black screen that never plays. It takes the status, as the iPhone's player can send
  // `statusChange` just before its own `status` changes
  const startedReload = useRef<number | null>(null);
  // Whether any load of the stream got to the video, from when on its position means something
  const hasLoaded = useRef(false);
  // Whether the video stays paused since the User reported a problem, even one that loads meanwhile
  const staysPaused = useRef(false);
  const startWhenReady = useEffectEvent((status: VideoPlayerStatus) => {
    if (status !== 'readyToPlay' || startedReload.current === reloadCount) {
      return;
    }
    startedReload.current = reloadCount;
    hasLoaded.current = true;
    movingTo.current = startAt;
    player.currentTime = startAt;
    if (!staysPaused.current) {
      player.play();
    }
  });

  useEventListener(player, 'statusChange', ({status}) => {
    // Before a load starts below, which moves the video again
    if (status === 'readyToPlay') {
      movingTo.current = null;
    }
    if (status === 'error') {
      handleError();
    }
    startWhenReady(status);
  });

  // Android's player starts on the stream's default Audio Track but not on its default subtitles,
  // so the Player picks them itself
  const pickDefaultSubtitles = useEffectEvent((subtitleTracks: SubtitleTrack[]) => {
    pickedSubtitlesForReload.current = reloadCount;
    const defaultTrack =
      subtitleTracks.find(track => track.isDefault) ??
      // After a reload, Android's player stays on the audio that the User picked, which can have some
      subtitlesToSwitchTo(stream.audioTracks, subtitleTracks, {
        audioTrack: player.audioTrack,
        availableAudioTracks: player.availableAudioTracks,
        subtitleTrack: null,
      }) ??
      null;
    pickedSubtitles.current = defaultTrack;
    player.subtitleTrack = defaultTrack;
  });

  // The video can load, and be ready, before the Player listens to it. The iPhone's player can be
  // ready before it knows the subtitles: the event below then comes later
  const catchUpWithPlayer = useEffectEvent(() => {
    const subtitleTracks = player.availableSubtitleTracks;
    const hasSubtitles = stream.textTracks.length > 0 || hasForcedSubtitles(stream.audioTracks);
    const knowsSubtitles = subtitleTracks.length > 0 || !hasSubtitles;
    if (player.status === 'readyToPlay' && knowsSubtitles) {
      pickDefaultSubtitles(subtitleTracks);
    }
    startWhenReady(player.status);
  });
  // biome-ignore lint/correctness/useExhaustiveDependencies: once for each player, not each render
  useEffect(() => {
    catchUpWithPlayer();
  }, [player]);

  // The event comes once per load, even for a video without subtitles: what the User picks then
  // stays, while a reload starts on the default again. The iPhone's player also sends it for a load
  // that failed, without a duration, once its reload has started
  useEventListener(player, 'sourceLoad', ({availableSubtitleTracks, duration}) => {
    if (duration > 0) {
      pickDefaultSubtitles(availableSubtitleTracks);
    }
  });

  // The forced subtitles of the audio show while subtitles are off, whatever the phone's own player
  // does with them
  const showForcedSubtitles = useEffectEvent((changed: Partial<VideoTracks>) => {
    // The Player picks those of each load above
    if (pickedSubtitlesForReload.current !== reloadCount) {
      return;
    }
    const {audioTrack, availableAudioTracks, availableSubtitleTracks} = player;
    const subtitleTrack = pickedSubtitles.current ?? player.subtitleTrack;
    const video = {audioTrack, availableAudioTracks, subtitleTrack, ...changed};
    const track = subtitlesToSwitchTo(stream.audioTracks, availableSubtitleTracks, video);
    if (track !== undefined) {
      player.subtitleTrack = track;
    }
  });
  useEventListener(player, 'audioTrackChange', ({audioTrack}) => {
    showForcedSubtitles({audioTrack});
  });
  useEventListener(player, 'subtitleTrackChange', ({subtitleTrack}) => {
    pickedSubtitles.current = null;
    showForcedSubtitles({subtitleTrack});
  });

  useEventListener(player, 'timeUpdate', ({currentTime}) => {
    const isMoving = movingTo.current !== null && Math.abs(currentTime - movingTo.current) > 2;
    // Until a load starts, the video isn't where the User stopped, which this would lose
    if (startedReload.current === reloadCount && !isMoving) {
      movingTo.current = null;
      handleTimeUpdate(currentTime);
      setPositionSeconds(currentTime);
    }
  });

  useEventListener(player, 'playingChange', ({isPlaying}) => {
    if (isPlaying) {
      staysPaused.current = false;
    } else {
      savePosition();
    }
  });

  // The system can end a hidden app without telling it
  useEffect(() => {
    const subscription = AppState.addEventListener('change', state => {
      if (state !== 'active') {
        savePosition();
      }
    });
    return () => {
      subscription.remove();
    };
  }, [savePosition]);

  useEventListener(player, 'playToEnd', () => {
    if (automaticNext.handleEnded()) {
      // Android's player still wants to play, and would after a jump back
      player.pause();
      setHasEnded(true);
    }
  });

  // A reload plays the stream again from where it stopped, which an error gets one of
  useEffect(() => {
    if (reloadCount === 0) {
      return;
    }
    // Android's player still wants to play after an error, and would play from 0 until the jump
    player.pause();
    player.replaceAsync(stream.url).catch(handleError);
  }, [player, stream.url, reloadCount, handleError]);

  const casting = useCasting(
    NATIVE_CAST_SENDER,
    stream,
    castingPlayer(player, position, hasEnded),
    message => {
      toast.error(message);
    },
  );

  const reportProblem = (shown: ShownChoices, initialCategory: ProblemCategory | null = null) => {
    staysPaused.current = true;
    player.pause();
    openReportProblem(
      {
        ...shown,
        mediaFileId: stream.mediaFileId,
        positionSeconds: hasLoaded.current ? position() : null,
        device: deviceDescription(),
      },
      initialCategory,
    );
  };

  if (errorMessage !== null && !Platform.isTV) {
    return (
      <PlayerCover title={title} subtitle={subtitle} onClose={onClose}>
        <Text accessibilityRole="alert" className="text-center text-sm text-white/70">
          {errorMessage}
        </Text>
        <View className="mt-group">
          <Host matchContents>
            <Button
              variant="outlined"
              label={t($ => $.core.reportProblem.title)}
              onPress={() => {
                reportProblem(NOTHING_SHOWN, 'player');
              }}
            />
          </Host>
        </View>
      </PlayerCover>
    );
  }

  return (
    <View className="flex-1 bg-black">
      <VideoView
        player={player}
        style={{flex: 1}}
        // Those of a TV work with its remote, but the phone's can't show Thumbnails
        nativeControls={Platform.isTV}
        allowsPictureInPicture={false}
        // Our controls cover what iOS would find in a paused video, such as text to copy
        allowsVideoFrameAnalysis={false}
        contentFit="contain"
      />
      {errorMessage !== null && (
        <Text className="absolute inset-x-0 bottom-24 px-group text-center text-sm text-white">
          {errorMessage}
        </Text>
      )}
      {casting.connecting !== null ? (
        <CastConnecting label={casting.connecting.label} onCancel={casting.connecting.cancel} />
      ) : (
        !Platform.isTV && (
          <PlayerControls
            // Afresh for each load, which a drag of the last one mustn't move
            key={reloadCount}
            player={player}
            mediaFileId={stream.mediaFileId}
            audioTracks={stream.audioTracks}
            markers={stream.markers}
            title={title}
            subtitle={subtitle}
            previous={previous}
            next={next}
            positionSeconds={positionSeconds}
            hasEnded={hasEnded}
            automaticNext={automaticNext}
            onSeek={seconds => {
              // Forward stops at the end, where the video still has nothing left to play
              if (seconds < player.duration) {
                setHasEnded(false);
              }
              movingTo.current = seconds;
              player.currentTime = seconds;
              // At once, as the video only says so once it plays from there
              handleTimeUpdate(seconds);
              setPositionSeconds(seconds);
            }}
            onCast={casting.cast}
            onReportProblem={() => {
              reportProblem(hasLoaded.current ? shownChoices(player, t) : NOTHING_SHOWN);
            }}
            onClose={onClose}
          />
        )
      )}
    </View>
  );
}

/** Returns the names of what plays, forced subtitles included. It always plays in Auto. */
function shownChoices(player: VideoPlayer, t: TFunction<'core'>): ShownChoices {
  const {audio, subtitles} = playingTrackNames(player);
  const height = player.videoTrack?.size.height;
  return {
    audio,
    subtitles: subtitles ?? t($ => $.core.player.subtitlesOff),
    quality: height ? t($ => $.core.player.autoWithHeight, {height}) : t($ => $.core.player.auto),
  };
}

/** The cover of the paused video while the TV takes over, in place of the controls. */
function CastConnecting({label, onCancel}: {label: string; onCancel: () => void}) {
  const {t} = useTranslation('core');
  useAnnouncement(label);

  return (
    <View className="absolute inset-0 items-center justify-center gap-group bg-scrim px-group">
      <ActivityIndicator color="white" />
      <Text className="text-center font-semibold text-lg text-white">{label}</Text>
      <Host matchContents>
        <Button variant="outlined" label={t($ => $.core.controls.cancel)} onPress={onCancel} />
      </Host>
    </View>
  );
}

/** Returns the video for casting to control it, and to read what it shows. */
function castingPlayer(
  player: VideoPlayer,
  position: () => number,
  hasEnded: boolean,
): CastingPlayer {
  return {
    snapshot: () => ({
      positionSeconds: position(),
      // While the video loads, it isn't playing, even when the User didn't pause it
      isPaused: hasEnded || (player.status === 'readyToPlay' && !player.playing),
      // The TV starts with the User's preferred tracks, not with those that play here. The phone
      // always plays in Auto
      tracks: null,
      quality: null,
    }),
    pause: () => {
      player.pause();
    },
    play: () => {
      player.play();
    },
  };
}
