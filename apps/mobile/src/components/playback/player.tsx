import {Button} from '@expo/ui';
import {
  type ReadyStream,
  usePlayerPlayback,
  useStreamPlayback,
} from '@watchclub/core/playback/player';
import {type CastingPlayer, useCasting} from '@watchclub/core/playback-sessions/casting';
import {useEventListener} from 'expo';
import {Redirect, router} from 'expo-router';
import {useVideoPlayer, type VideoPlayer, VideoView} from 'expo-video';
import {useEffect, useRef, useState} from 'react';
import {useTranslation} from 'react-i18next';
import {ActivityIndicator, AppState, Platform, Text, View} from 'react-native';
import {toast} from 'sonner-native';
import {Host} from '@/components/host';
import {StatusScreen} from '@/components/layouts/status-screen';
import {CastButton} from '@/components/playback-sessions/cast-button';
import {NATIVE_CAST_SENDER} from '@/components/playback-sessions/cast-sender';
import {useAnnouncement} from '@/components/text';

/** The time iOS takes at most to slide a sheet out, which it doesn't tell the end of */
const SHEET_CLOSING_MS = 700;

/** The time the Cast button stays after a touch, about as long as the phone's own controls */
const CONTROLS_TIMEOUT_MS = 4000;

/**
 * The Player, where a User watches a Media File from where they stopped: the video with the phone's or
 * the TV's own controls, which hold its audio and subtitle menus. When an error stops it, it
 * reloads the stream once from where it stopped, then shows the error. Once the User plays in
 * another Player, it stops and says so. It opens the Remote once they cast to a TV, or when they're
 * already on one.
 */
export function Player({
  mediaFileId,
  onOpenMediaFile,
  onClose,
}: {
  mediaFileId: string;
  /** Opens another Media File in the Player, such as the next TV Show Episode's */
  onOpenMediaFile: (mediaFileId: string) => void;
  /** Leaves the Player, such as when nothing follows the video */
  onClose: () => void;
}) {
  const {t} = useTranslation('core');
  const playback = usePlayerPlayback(mediaFileId, {
    openMediaFile: onOpenMediaFile,
    close: onClose,
  });
  const isSheetGone = useIsSheetGone();

  if (playback.stream.status === 'ready') {
    return (
      // A new player for each stream, which starts it on its own tracks
      <Stream
        key={playback.stream.url}
        stream={playback.stream}
        onEnded={playback.handleMediaFileEnded}
      />
    );
  }

  if (playback.stream.status === 'playingElsewhere') {
    return <PlayingElsewhere />;
  }

  if (playback.stream.status === 'onTv' && isSheetGone) {
    // Replaces the Player's screen: Back would play here again
    return <Redirect href="/remote" />;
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
 * Returns whether the sheet of the Versions, which the Player replaces, is gone from over it. iOS
 * breaks the header of a sheet that opens meanwhile, such as the Remote, which then can't close.
 */
function useIsSheetGone(): boolean {
  const [isGone, setIsGone] = useState(Platform.OS !== 'ios');

  useEffect(() => {
    const timeout = setTimeout(() => {
      setIsGone(true);
    }, SHEET_CLOSING_MS);
    return () => {
      clearTimeout(timeout);
    };
  }, []);
  return isGone;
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
 * how far the User is, and casts to a TV.
 */
function Stream({stream, onEnded}: {stream: ReadyStream; onEnded: () => void}) {
  const {
    reloadCount,
    startAt,
    errorMessage,
    position,
    handleTimeUpdate,
    savePosition,
    handleError,
  } = useStreamPlayback(stream);

  const player = useVideoPlayer(stream.url, video => {
    // Says where the video is every second, which it only does when asked for an interval
    video.timeUpdateEventInterval = 1;
    video.currentTime = startAt;
    video.play();
  });

  useEventListener(player, 'statusChange', ({status}) => {
    if (status === 'error') {
      handleError();
    }
  });

  // Android's player starts on the stream's default Audio Track but not on its default subtitles,
  // so the Player picks them itself, once per load of this stream (`Stream` remounts per stream, so
  // `reloadCount` identifies each load): what the User picks then stays, while a reload starts on
  // the default again
  const pickedSubtitlesForReload = useRef<number | null>(null);
  useEventListener(player, 'availableSubtitleTracksChange', ({availableSubtitleTracks}) => {
    if (pickedSubtitlesForReload.current === reloadCount) {
      return;
    }
    pickedSubtitlesForReload.current = reloadCount;
    player.subtitleTrack = availableSubtitleTracks.find(track => track.isDefault) ?? null;
  });

  useEventListener(player, 'timeUpdate', ({currentTime}) => {
    handleTimeUpdate(currentTime);
  });

  useEventListener(player, 'playingChange', ({isPlaying}) => {
    if (!isPlaying) {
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

  useEventListener(player, 'playToEnd', onEnded);

  // A reload plays the stream again from where it stopped, which an error gets one of
  useEffect(() => {
    if (reloadCount === 0) {
      return;
    }
    player.replaceAsync(stream.url).then(() => {
      player.currentTime = startAt;
      player.play();
    }, handleError);
  }, [player, stream.url, reloadCount, startAt, handleError]);

  const casting = useCasting(
    NATIVE_CAST_SENDER,
    stream,
    castingPlayer(player, position),
    message => {
      toast.error(message);
    },
  );
  const {isRecentlyTouched, handleTouch} = useRecentTouch();

  return (
    <View className="flex-1 bg-black" onTouchStart={handleTouch}>
      <VideoView
        player={player}
        style={{flex: 1}}
        nativeControls={casting.connecting === null}
        allowsPictureInPicture={false}
        contentFit="contain"
      />
      {errorMessage !== null ? (
        <Text className="absolute inset-x-0 bottom-24 px-group text-center text-sm text-white">
          {errorMessage}
        </Text>
      ) : null}
      {casting.connecting !== null ? (
        <CastConnecting label={casting.connecting.label} onCancel={casting.connecting.cancel} />
      ) : casting.cast !== null ? (
        // Under the iPhone's own controls of the corner, where Android has none
        <CastButton
          isShown={isRecentlyTouched}
          onPress={casting.cast}
          className="absolute top-14 right-2"
        />
      ) : null}
    </View>
  );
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

/**
 * Returns whether the User touched the Player, or opened it, a moment ago, and the handler of its
 * touches. The Cast button shows then, as expo-video doesn't tell when the phone's controls do.
 */
function useRecentTouch(): {isRecentlyTouched: boolean; handleTouch: () => void} {
  const [touchedAt, setTouchedAt] = useState<number | null>(() => Date.now());

  useEffect(() => {
    if (touchedAt === null) {
      return;
    }
    const timeout = setTimeout(() => {
      setTouchedAt(null);
    }, CONTROLS_TIMEOUT_MS);
    return () => {
      clearTimeout(timeout);
    };
  }, [touchedAt]);

  return {
    isRecentlyTouched: touchedAt !== null,
    handleTouch: () => {
      setTouchedAt(Date.now());
    },
  };
}

/** Returns the video for casting to control it, and to read what it shows. */
function castingPlayer(player: VideoPlayer, position: () => number): CastingPlayer {
  return {
    snapshot: () => ({
      positionSeconds: position(),
      // While the video loads, it isn't playing, even when the User didn't pause it
      isPaused: player.status === 'readyToPlay' && !player.playing,
      // expo-video names the tracks that play, but the API wants their IDs. It always plays in Auto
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
