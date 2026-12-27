/** The phone's own controls of the Player, over the video, in the web Player's layout. */
import type {AudioTrackChoice, Marker} from '@watchclub/api';
import type {AutomaticNext} from '@watchclub/core/playback/next-countdown';
import {formatPosition, type PlaybackMove, SKIP_SECONDS} from '@watchclub/core/playback/player';
import {type Thumbnail, thumbnailAt, useThumbnails} from '@watchclub/core/playback/thumbnails';
import {useEvent} from 'expo';
import {SymbolView, type SymbolViewProps} from 'expo-symbols';
import {VideoAirPlayButton, type VideoPlayer} from 'expo-video';
import {type ReactNode, useCallback, useEffect, useRef, useState} from 'react';
import {useTranslation} from 'react-i18next';
import {
  ActivityIndicator,
  Platform,
  Pressable,
  Text,
  useWindowDimensions,
  View,
} from 'react-native';
import Animated from 'react-native-reanimated';
import {useSafeAreaInsets} from 'react-native-safe-area-context';
import {PlayOrPauseSymbol} from '@/components/play-symbol';
import {PlayerPrompts} from '@/components/playback/player-prompts';
import {SeekSlider} from '@/components/playback/seek-slider';
import {ThumbnailImage} from '@/components/playback/thumbnail';
import {TrackSheet} from '@/components/playback/track-sheet';
import {CastButton} from '@/components/playback-sessions/cast-button';
import {useIsScreenReaderOn} from '@/screen-reader';

/** The time the controls stay after a touch */
const CONTROLS_TIMEOUT_MS = 4000;

/** The time the controls take to appear and to go */
const FADE_MS = 150;

/** The time a video loads for, such as after a jump, before a spinner replaces the buttons */
const SPINNER_DELAY_MS = 500;

/** The room under the prompts, in points, for the seek bar and the buttons below it */
const PROMPTS_BOTTOM = 104;

/** The color of what's left of the video on the seek bar, over the video */
const TRACK_COLOR = 'rgba(255, 255, 255, 0.3)';

/**
 * The controls, which a tap on the video shows or hides. They hide by themselves once the User lets the
 * video play, and only the seek bar stays while they look for a scene. They stay once it ended.
 */
export function PlayerControls({
  player,
  mediaFileId,
  audioTracks,
  markers,
  title,
  subtitle,
  previous,
  next,
  positionSeconds,
  hasEnded,
  automaticNext,
  onSeek,
  onCast,
  onReportProblem,
  onClose,
}: {
  player: VideoPlayer;
  mediaFileId: string;
  /** The stream's, with their forced subtitles */
  audioTracks: readonly AudioTrackChoice[];
  /** The parts of the video that WatchClub found, such as its Intro */
  markers: Marker[];
  title: string;
  subtitle: string | null;
  previous?: PlaybackMove;
  next?: PlaybackMove;
  positionSeconds: number;
  /** Whether the video stays on its last picture, as the User canceled what comes next */
  hasEnded: boolean;
  automaticNext: AutomaticNext;
  /** Moves the video to a second of it */
  onSeek: (seconds: number) => void;
  /** Casts to a TV, or null where the phone can't */
  onCast: (() => void) | null;
  onReportProblem: () => void;
  onClose: () => void;
}) {
  const {t} = useTranslation(['core', 'mobile']);
  const padding = useControlsPadding();
  const {isPlaying} = useEvent(player, 'playingChange', {isPlaying: player.playing});
  const {status} = useEvent(player, 'statusChange', {status: player.status});
  const [isDragging, setIsDragging] = useState(false);
  const [isTrackSheetOpen, setIsTrackSheetOpen] = useState(false);
  const [isAirPlayListOpen, setIsAirPlayListOpen] = useState(false);

  // Android's player goes idle at the end
  const isLoading = useIsLoading(status === 'readyToPlay' || hasEnded);
  const isScreenReaderOn = useIsScreenReaderOn();
  const {
    isShown: areControlsShown,
    toggle,
    keepShown,
  } = useAutoHide({
    canHide: isPlaying && !isDragging && !isTrackSheetOpen && !isAirPlayListOpen,
    mustShow: hasEnded || isScreenReaderOn,
  });

  // Not known before the video loads
  const durationSeconds = Number.isFinite(player.duration) ? player.duration : 0;
  const skip = (seconds: number) => {
    // The position would become 0, and the User would lose where they stopped
    if (durationSeconds === 0) {
      return;
    }
    onSeek(Math.min(Math.max(positionSeconds + seconds, 0), durationSeconds));
  };
  // Hidden rather than gone, as the seek bar would move
  const restStyle = {opacity: isDragging ? 0 : 1};
  const restPointerEvents = isDragging ? 'none' : 'box-none';

  return (
    <View className="absolute inset-0" onTouchStart={keepShown}>
      <Pressable
        // Nothing to show or hide with a screen reader, which the controls stay for
        accessible={!isScreenReaderOn}
        accessibilityRole="button"
        accessibilityLabel={
          areControlsShown
            ? t($ => $.mobile.player.hideControls)
            : t($ => $.mobile.player.showControls)
        }
        onPress={toggle}
        className="absolute inset-0"
      />

      <Animated.View
        pointerEvents={areControlsShown ? 'box-none' : 'none'}
        className="absolute inset-0"
        style={{
          opacity: areControlsShown ? 1 : 0,
          transitionProperty: 'opacity',
          transitionDuration: FADE_MS,
        }}
      >
        {/* The shades behind the controls, at the top and the bottom of the video */}
        <View
          pointerEvents="none"
          className="absolute inset-0 bg-linear-to-t from-black/80 via-black/40 to-black/80"
        />

        <View
          pointerEvents={restPointerEvents}
          className="absolute inset-0 flex-row items-center justify-center gap-8"
          style={restStyle}
        >
          {!isLoading && (
            <>
              <IconButton
                label={t($ => $.core.player.backSeconds, {seconds: SKIP_SECONDS})}
                symbol={{ios: 'gobackward.10', android: 'replay_10'}}
                symbolSize={40}
                className="size-16"
                onPress={() => {
                  skip(-SKIP_SECONDS);
                }}
              />
              <RoundButton
                label={isPlaying ? t($ => $.core.player.pause) : t($ => $.core.player.play)}
                className="size-20"
                onPress={() => {
                  if (isPlaying) {
                    player.pause();
                  } else {
                    if (hasEnded) {
                      // A finished video doesn't start over by itself
                      onSeek(0);
                    }
                    player.play();
                  }
                }}
              >
                <PlayOrPauseSymbol isPaused={!isPlaying} color="white" size={56} />
              </RoundButton>
              <IconButton
                label={t($ => $.core.player.forwardSeconds, {seconds: SKIP_SECONDS})}
                symbol={{ios: 'goforward.10', android: 'forward_10'}}
                symbolSize={40}
                className="size-16"
                onPress={() => {
                  skip(SKIP_SECONDS);
                }}
              />
            </>
          )}
        </View>

        <View pointerEvents="box-none" className="flex-1 justify-between" style={padding}>
          <View pointerEvents={restPointerEvents} style={restStyle}>
            <PlayerHeader title={title} subtitle={subtitle} onClose={onClose}>
              <IconButton
                label={t($ => $.mobile.player.audioAndSubtitles)}
                symbol={{ios: 'captions.bubble', android: 'subtitles'}}
                onPress={() => {
                  setIsTrackSheetOpen(true);
                }}
              />
              <IconButton
                label={t($ => $.core.reportProblem.title)}
                symbol={{ios: 'flag', android: 'flag'}}
                onPress={onReportProblem}
              />
              {Platform.OS === 'ios' && (
                <VideoAirPlayButton
                  tint="white"
                  activeTint="white"
                  style={{width: 44, height: 44}}
                  onBeginPresentingRoutes={() => {
                    setIsAirPlayListOpen(true);
                  }}
                  onEndPresentingRoutes={() => {
                    setIsAirPlayListOpen(false);
                  }}
                />
              )}
              {onCast !== null && <CastButton onPress={onCast} />}
            </PlayerHeader>
          </View>

          <View pointerEvents="box-none">
            <SeekBar
              mediaFileId={mediaFileId}
              positionSeconds={positionSeconds}
              durationSeconds={durationSeconds}
              onDraggingChange={setIsDragging}
              onSeek={onSeek}
              onSkip={skip}
            />
            <View
              pointerEvents={restPointerEvents}
              className="flex-row items-center"
              style={restStyle}
            >
              <View className="flex-1 items-start">
                {previous !== undefined && <MoveButton move={previous} direction="previous" />}
              </View>
              <Text className="px-2 text-sm text-white/90 tabular-nums">
                {/* i18next-instrument-ignore: a separator, the same in every language */}
                {`${formatPosition(positionSeconds)} / ${formatPosition(durationSeconds)}`}
              </Text>
              <View className="flex-1 items-end">
                {next !== undefined && <MoveButton move={next} direction="next" />}
              </View>
            </View>
          </View>
        </View>
      </Animated.View>

      {isLoading && (
        <View pointerEvents="none" className="absolute inset-0 items-center justify-center">
          <ActivityIndicator
            color="white"
            size="large"
            accessibilityLabel={t($ => $.core.contents.loading)}
          />
        </View>
      )}

      {/* Not among the controls, as they stay once these hide. The Thumbnail takes their place in a drag */}
      <View
        pointerEvents="box-none"
        className="absolute inset-0 justify-end"
        style={{...padding, paddingBottom: padding.paddingBottom + PROMPTS_BOTTOM}}
      >
        <PlayerPrompts
          markers={markers}
          automaticNext={automaticNext}
          positionSeconds={positionSeconds}
          durationSeconds={durationSeconds}
          isHidden={isDragging || isTrackSheetOpen || isAirPlayListOpen}
          onSeek={onSeek}
        />
      </View>

      {isTrackSheetOpen && (
        <TrackSheet
          player={player}
          audioTracks={audioTracks}
          onClose={() => {
            setIsTrackSheetOpen(false);
          }}
        />
      )}
    </View>
  );
}

/**
 * The Player before its video plays, or when it can't: its content in the middle, under Back and the
 * titles, once it has them.
 */
export function PlayerCover({
  title,
  subtitle,
  onClose,
  children,
}: {
  title?: string;
  subtitle?: string | null;
  onClose: () => void;
  children: ReactNode;
}) {
  const padding = useControlsPadding();
  return (
    <View className="flex-1 items-center justify-center bg-black px-group">
      {children}
      {/* A TV's remote has its own Back */}
      {!Platform.isTV && (
        <View pointerEvents="box-none" className="absolute inset-x-0 top-0" style={padding}>
          <PlayerHeader title={title} subtitle={subtitle} onClose={onClose} />
        </View>
      )}
    </View>
  );
}

/** The top of the Player: Back, the titles once it has them, and the buttons on their right. */
function PlayerHeader({
  title,
  subtitle = null,
  onClose,
  children,
}: {
  title?: string;
  subtitle?: string | null;
  onClose: () => void;
  children?: ReactNode;
}) {
  const {t} = useTranslation('core');
  return (
    <View pointerEvents="box-none" className="flex-row items-center gap-tight">
      <IconButton
        label={t($ => $.core.controls.back)}
        symbol={{ios: 'chevron.backward', android: 'arrow_back'}}
        onPress={onClose}
      />
      <View pointerEvents="none" className="flex-1">
        {title !== undefined && (
          <Text
            accessibilityRole="header"
            numberOfLines={1}
            className="font-semibold text-base text-white"
          >
            {title}
          </Text>
        )}
        {subtitle !== null && (
          <Text numberOfLines={1} className="text-sm text-white/70">
            {subtitle}
          </Text>
        )}
      </View>
      {children}
    </View>
  );
}

/** The seek bar, with the scene and its time above the User's finger while they drag. */
function SeekBar({
  mediaFileId,
  positionSeconds,
  durationSeconds,
  onDraggingChange,
  onSeek,
  onSkip,
}: {
  mediaFileId: string;
  positionSeconds: number;
  durationSeconds: number;
  /** Takes whether the User drags the bar */
  onDraggingChange: (isDragging: boolean) => void;
  onSeek: (seconds: number) => void;
  onSkip: (seconds: number) => void;
}) {
  const thumbnails = useThumbnails(mediaFileId);
  const [draggedTo, setDraggedTo] = useState<number | null>(null);
  const [barWidth, setBarWidth] = useState(0);

  return (
    <View
      // Its ends stay clear of the screen's edges, where a drag means Back
      className="mx-5"
      onLayout={({nativeEvent}) => {
        setBarWidth(nativeEvent.layout.width);
      }}
    >
      {draggedTo !== null && (
        <SeekPreview
          thumbnail={thumbnailAt(thumbnails, draggedTo)}
          seconds={draggedTo}
          fingerX={(draggedTo / durationSeconds) * barWidth}
          barWidth={barWidth}
        />
      )}
      <SeekSlider
        positionSeconds={draggedTo ?? positionSeconds}
        durationSeconds={durationSeconds}
        trackColor={TRACK_COLOR}
        onDrag={seconds => {
          setDraggedTo(seconds);
          onDraggingChange(seconds !== null);
        }}
        onSeek={onSeek}
        onSkip={onSkip}
      />
    </View>
  );
}

/**
 * The Thumbnail over its time, centered on the User's finger but inside the bar's ends. Only the time
 * until the server made the Thumbnails.
 */
function SeekPreview({
  thumbnail,
  seconds,
  fingerX,
  barWidth,
}: {
  thumbnail?: Thumbnail;
  seconds: number;
  /** In points from the bar's left end */
  fingerX: number;
  barWidth: number;
}) {
  const {width, height} = useWindowDimensions();
  const boxWidth = width > height ? 192 : 160;
  const left = Math.min(Math.max(fingerX - boxWidth / 2, 0), barWidth - boxWidth);

  return (
    <View
      pointerEvents="none"
      className="absolute bottom-full items-center gap-tight pb-1"
      style={{width: boxWidth, left}}
    >
      {thumbnail && (
        <View className="overflow-hidden rounded-control border border-white/20">
          <ThumbnailImage thumbnail={thumbnail} maxWidth={boxWidth - 2} maxHeight={boxWidth - 2} />
        </View>
      )}
      <Text className="overflow-hidden rounded-md bg-black/80 px-2 py-1 text-white text-xs tabular-nums">
        {formatPosition(seconds)}
      </Text>
    </View>
  );
}

/**
 * The button that moves to the previous or next Media File, with its name. It's disabled for a TV Show
 * Episode that isn't in the Library, which screen readers say.
 */
function MoveButton({move, direction}: {move: PlaybackMove; direction: 'previous' | 'next'}) {
  const {t} = useTranslation('core');
  const {name, play, missingEpisodeMessage} = move;
  return (
    <Pressable
      accessibilityRole="button"
      accessibilityLabel={t($ => $.core.player.playTarget, {name})}
      accessibilityHint={missingEpisodeMessage ?? undefined}
      disabled={play === null}
      onPress={() => {
        play?.();
      }}
      className="h-12 max-w-full flex-row items-center gap-1.5 rounded-full px-2 active:bg-white/20 disabled:opacity-40"
    >
      <SymbolView
        name={
          direction === 'previous'
            ? {ios: 'backward.end.fill', android: 'skip_previous'}
            : {ios: 'forward.end.fill', android: 'skip_next'}
        }
        tintColor="white"
        size={20}
      />
      <Text numberOfLines={1} className="shrink font-medium text-sm text-white">
        {name}
      </Text>
    </Pressable>
  );
}

/** A button of the Player that only shows one of the platform's symbols. */
function IconButton({
  label,
  symbol,
  symbolSize = 24,
  onPress,
  className,
}: {
  label: string;
  symbol: SymbolViewProps['name'];
  symbolSize?: number;
  onPress: () => void;
  className?: string;
}) {
  return (
    <RoundButton label={label} onPress={onPress} className={className}>
      <SymbolView name={symbol} tintColor="white" size={symbolSize} />
    </RoundButton>
  );
}

/** A button of the Player, round once pressed, around the symbol it holds. */
function RoundButton({
  label,
  onPress,
  className = 'size-touch-target',
  children,
}: {
  label: string;
  onPress: () => void;
  className?: string;
  children: ReactNode;
}) {
  return (
    <Pressable
      accessibilityRole="button"
      accessibilityLabel={label}
      onPress={onPress}
      className={`items-center justify-center rounded-full active:bg-white/20 ${className}`}
    >
      {children}
    </Pressable>
  );
}

/**
 * Returns the space that keeps what the Player shows over its video out of the notch, the round corners
 * and the home bar.
 */
function useControlsPadding(): {
  paddingTop: number;
  paddingBottom: number;
  paddingLeft: number;
  paddingRight: number;
} {
  const {top, bottom, left, right} = useSafeAreaInsets();
  return {
    paddingTop: Math.max(top, 12),
    paddingBottom: Math.max(bottom, 12),
    paddingLeft: Math.max(left, 12),
    paddingRight: Math.max(right, 12),
  };
}

/**
 * Returns whether the controls show, what shows or hides them, and what keeps them a while longer, as
 * a touch does. They show at first, and hide by themselves 4 seconds later while they `canHide`.
 * `mustShow` shows them whatever the User does, and they're still there once it's over.
 */
function useAutoHide({canHide, mustShow}: {canHide: boolean; mustShow: boolean}): {
  isShown: boolean;
  toggle: () => void;
  keepShown: () => void;
} {
  const [isShown, setIsShown] = useState(true);
  const hideTimer = useRef<ReturnType<typeof setTimeout>>(undefined);
  const willHide = isShown && canHide && !mustShow;

  useEffect(() => {
    if (mustShow) {
      setIsShown(true);
    }
  }, [mustShow]);

  // Starts the time again, which ends once the controls can't hide
  const keepShown = useCallback(() => {
    clearTimeout(hideTimer.current);
    if (willHide) {
      hideTimer.current = setTimeout(() => {
        setIsShown(false);
      }, CONTROLS_TIMEOUT_MS);
    }
  }, [willHide]);

  useEffect(() => {
    keepShown();
    return () => {
      clearTimeout(hideTimer.current);
    };
  }, [keepShown]);

  return {
    isShown: isShown || mustShow,
    toggle: () => {
      setIsShown(mustShow || !isShown);
    },
    keepShown,
  };
}

/**
 * Returns whether the video loads for long enough to say so. A short wait after a jump leaves the
 * buttons there, for the User to jump again.
 */
function useIsLoading(isReady: boolean): boolean {
  const [isLoading, setIsLoading] = useState(!isReady);

  useEffect(() => {
    if (isReady) {
      setIsLoading(false);
      return;
    }
    if (isLoading) {
      return;
    }
    const timeout = setTimeout(() => {
      setIsLoading(true);
    }, SPINNER_DELAY_MS);
    return () => {
      clearTimeout(timeout);
    };
  }, [isReady, isLoading]);

  // At once when it's ready, before the state follows
  return !isReady && isLoading;
}
