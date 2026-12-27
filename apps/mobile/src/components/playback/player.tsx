import {Button} from '@expo/ui';
import type {ProblemCategory} from '@watchclub/api';
import {useAutomaticNext} from '@watchclub/core/playback/next-countdown';
import {
  type PlaybackMove,
  type ReadyStream,
  usePlayerPlayback,
  useStreamPlayback,
} from '@watchclub/core/playback/player';
import {useCasting} from '@watchclub/core/playback-sessions/casting';
import {NOTHING_SHOWN, type ShownChoices} from '@watchclub/core/problem-reports/problem-reports';
import {useReleasingSharedObject} from 'expo';
import {Redirect, router} from 'expo-router';
import {createVideoPlayer, type VideoPlayer, VideoView} from 'expo-video';
import type {TFunction} from 'i18next';
import {useEffect, useEffectEvent, useMemo, useRef, useState} from 'react';
import {useTranslation} from 'react-i18next';
import {ActivityIndicator, AppState, Platform, Text, View} from 'react-native';
import {toast} from 'sonner-native';
import {Host} from '@/components/host';
import {StatusScreen} from '@/components/layouts/status-screen';
import {createExpoPlayer} from '@/components/playback/expo-player';
import {PlayerControls, PlayerCover} from '@/components/playback/player-controls';
import {playingTrackNames} from '@/components/playback/tracks';
import {NATIVE_CAST_SENDER} from '@/components/playback-sessions/cast-sender';
import {deviceDescription} from '@/components/problem-reports/device-description';
import {openReportProblem} from '@/components/problem-reports/report-problem-route';
import {useAnnouncement} from '@/components/text';
import {THIS_SCREEN} from '@/this-screen';

/**
 * The Player, where a User watches a Media File from where they stopped: the video under our
 * own controls on a phone, and the system's on a TV. When an error stops it, it reloads the stream
 * once from where it stopped, then shows the error. Once the User plays on another Screen, it stops
 * and says so. It opens the Remote once they cast to a TV, or when another Screen plays the video
 * instead. The Remote on their other devices controls it, while the app is in front of them.
 */
export function Player({
  mediaFileId,
  startAt,
  takesOver,
  onOpenMediaFile,
  onClose,
}: {
  mediaFileId: string;
  /** The second to start at, rather than where the User stopped */
  startAt?: number;
  /** Whether to play here even when another Screen is connected, which then stops */
  takesOver?: boolean;
  /** Opens another Media File in the Player, such as the next TV Show Episode's */
  onOpenMediaFile: (mediaFileId: string) => void;
  /** Leaves the Player, such as when nothing follows the video */
  onClose: () => void;
}) {
  const {t} = useTranslation('core');
  const playback = usePlayerPlayback(mediaFileId, {
    screen: THIS_SCREEN,
    startAt,
    takesOver,
    openMediaFile: onOpenMediaFile,
    close: onClose,
  });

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

  if (playback.status === 'onActiveScreen') {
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

/** The screen in place of the video once the User plays on another Screen, with a way back home. */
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
  const {t} = useTranslation('core');
  const playback = useStreamPlayback(stream);
  const {
    reloadCount,
    startAt,
    errorMessage,
    position,
    handleTimeUpdate,
    savePosition,
    handleError,
  } = playback;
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
  // Whether any load of the stream got to the video, from when on its position means something
  const hasLoaded = useRef(false);
  // Whether the video stays paused since the User reported a problem, even one that loads meanwhile
  const staysPaused = useRef(false);
  // The tracks that play, which a reload goes on with
  const lastTracks = useRef(stream.startingTracks);

  // A new one for each load: after an error, neither platform's player plays another stream reliably
  const video = useReleasingSharedObject(() => {
    const newVideo = createVideoPlayer(stream.url);
    // Says where the video is every second, which it only does when asked for an interval
    newVideo.timeUpdateEventInterval = 1;
    return newVideo;
  }, [stream.url, reloadCount]);

  // biome-ignore lint/correctness/useExhaustiveDependencies: one for each video, which is one load of the stream
  const player = useMemo(
    () =>
      createExpoPlayer(video, {
        stream,
        startAt,
        tracks: lastTracks.current,
        startsPaused: staysPaused.current,
      }),
    [video],
  );

  const handlePosition = (seconds: number) => {
    handleTimeUpdate(seconds);
    setPositionSeconds(seconds);
  };
  const handleSeek = (seconds: number) => {
    // The User moves a video that ended back, unless it's to its end again
    setHasEnded(last => last && seconds >= video.duration);
    handlePosition(seconds);
  };
  const handlePlayingChange = (isPlaying: boolean) => {
    if (isPlaying) {
      staysPaused.current = false;
    } else {
      savePosition();
    }
  };
  // The latest one, as the User can have canceled what comes next since the video started
  const handleEnded = useEffectEvent(() => {
    if (automaticNext.handleEnded()) {
      // Android's player still wants to play, and would after a jump back
      video.pause();
      setHasEnded(true);
    }
  });
  const startPlayer = useEffectEvent(() =>
    player.start({
      onReady: () => {
        hasLoaded.current = true;
      },
      onTimeUpdate: handlePosition,
      onSeek: handleSeek,
      onPlayingChange: handlePlayingChange,
      onEnded: () => {
        handleEnded();
      },
      onFailed: handleError,
    }),
  );
  // biome-ignore lint/correctness/useExhaustiveDependencies: once for each player
  useEffect(() => startPlayer(), [player]);

  useEffect(
    () =>
      player.onChange(() => {
        lastTracks.current = player.shown()?.snapshot.tracks ?? lastTracks.current;
      }),
    [player],
  );

  const {link} = stream.screen;
  useEffect(() => link.control(player), [link, player]);

  useEffect(() => {
    const subscription = AppState.addEventListener('change', state => {
      if (state !== 'active') {
        // The system can end a hidden app without telling it
        savePosition();
      }
      // A phone that's locked, or shows another app, can't be controlled
      if (state === 'background') {
        link.disconnect();
      } else if (state === 'active') {
        link.connect();
      }
    });
    return () => {
      subscription.remove();
    };
  }, [savePosition, link]);

  const casting = useCasting(NATIVE_CAST_SENDER, {stream, playback, player}, message => {
    toast.error(message);
  });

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
        player={video}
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
            video={video}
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
            onCast={casting.cast}
            onReportProblem={() => {
              reportProblem(hasLoaded.current ? shownChoices(video, t) : NOTHING_SHOWN);
            }}
            onClose={onClose}
          />
        )
      )}
    </View>
  );
}

/** Returns the names of what plays, forced subtitles included. It always plays in Auto. */
function shownChoices(video: VideoPlayer, t: TFunction<'core'>): ShownChoices {
  const {audio, subtitles} = playingTrackNames(video);
  const height = video.videoTrack?.size.height;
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
