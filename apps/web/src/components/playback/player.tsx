import {Link, Navigate} from '@tanstack/react-router';
import * as videojs from '@videojs/react';
import {I18nProvider} from '@videojs/react/i18n';
import {type HlsJsAdapter, HlsJsVideo} from '@videojs/react/media/hlsjs-video';
import {VideoPlayer} from '@videojs/react/video';
import type {ProblemCategory} from '@watchclub/api';
import {useAutomaticNext} from '@watchclub/core/playback/next-countdown';
import {
  type PlaybackMove,
  type ReadyStream,
  SKIP_SECONDS,
  usePlayerPlayback,
  useStreamPlayback,
} from '@watchclub/core/playback/player';
import {duplicateQualityIndices, playlistName} from '@watchclub/core/playback/qualities';
import {
  type CastingPlayer,
  type PlayingStreams,
  useCasting,
} from '@watchclub/core/playback-sessions/casting';
import {
  NOTHING_SHOWN,
  type ReportedPlayback,
  type ShownChoices,
} from '@watchclub/core/problem-reports/problem-reports';
import {cn} from 'cn';
import Hls from 'hls.js';
import * as icons from 'lucide-react';
import {type ReactNode, useEffect, useId, useRef, useState} from 'react';
import {useTranslation} from 'react-i18next';
import {toast} from 'sonner';
import {PLAYER_ICON_BUTTON_CLASS, PlayerTopBarActions} from '@/components/playback/menus';
import {PlayerPrompts} from '@/components/playback/player-prompts';
import {SeekBar} from '@/components/playback/seek-bar';
import {CHROME_CAST_SENDER} from '@/components/playback-sessions/cast-sender';
import {
  type PlayerConnection,
  usePlayerConnection,
  useRemoteControl,
} from '@/components/playback-sessions/player-connection';
import {ReportProblemDialog} from '@/components/problem-reports/report-problem-dialog';
import {Button, buttonVariants} from '@/components/ui/button';
import {
  Empty,
  EmptyContent,
  EmptyDescription,
  EmptyHeader,
  EmptyMedia,
  EmptyTitle,
} from '@/components/ui/empty';

/**
 * The Player, where a User watches a Media File from where they stopped: full-viewport HLS video,
 * Phoenix-style auto-hiding controls with Quality, Audio, and Subtitles menus, keyboard shortcuts,
 * and previous/next Episode or Part navigation. When an error stops playback, it reloads the stream
 * once from where it stopped, then shows the error. Once the User plays in another Player, it stops
 * and says so. It opens the Remote once they cast to a TV, or when they're already on one. The Remote
 * on their other devices controls it.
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
  const playback = usePlayerPlayback(
    mediaFileId,
    {openMediaFile: onOpenMediaFile, close: onClose},
    startAt,
  );
  const connection = usePlayerConnection(playback);

  return (
    <main className="relative h-dvh w-full overflow-hidden bg-black text-white">
      {playback.status === 'ready' ? (
        // A new player for each stream, which starts it on its own tracks
        <Stream
          key={playback.stream.url}
          stream={playback.stream}
          connection={connection}
          title={playback.title}
          subtitle={playback.subtitle}
          previous={playback.previous}
          next={playback.next}
          onOpenMediaFile={onOpenMediaFile}
          onClose={onClose}
          onEnded={playback.handleMediaFileEnded}
        />
      ) : playback.status === 'failed' ? (
        <PlayerError message={playback.message} onClose={onClose} />
      ) : playback.status === 'playingElsewhere' ? (
        <PlayingElsewhere />
      ) : playback.status === 'onTv' ? (
        // Replaces the Player's page: Back would play here again
        <Navigate to="/remote" replace />
      ) : (
        <div className="relative size-full">
          <PlayerHeader onClose={onClose} className="absolute inset-x-0 top-0 z-30" />
          <PlayerLoader className="absolute inset-0" />
        </div>
      )}
    </main>
  );
}

/** A problem that the User is reporting: what the Player showed, and what's picked at first. */
interface OpenReport {
  playback: ReportedPlayback;
  initialCategory: ProblemCategory | null;
}

/**
 * The video stream and its Phoenix-style Video.js player: handles hls.js quality deduplication,
 * gestures, document hotkeys, buffering spinner, retry-once-on-error, casting, reporting a problem,
 * and saving how far the User is.
 */
function Stream({
  stream,
  connection,
  title,
  subtitle,
  previous,
  next,
  onOpenMediaFile,
  onClose,
  onEnded,
}: {
  stream: ReadyStream;
  /** The Player's, which outlives the stream */
  connection: PlayerConnection;
  title: string;
  subtitle: string | null;
  previous?: PlaybackMove;
  next?: PlaybackMove;
  onOpenMediaFile: (mediaFileId: string) => void;
  onClose: () => void;
  onEnded: () => void;
}) {
  const {i18n} = useTranslation();
  const {
    reloadCount,
    startAt,
    errorMessage,
    position,
    handleTimeUpdate,
    savePosition,
    handleError,
  } = useStreamPlayback(stream);
  // Here rather than in the prompt, so that Cancel survives a reload and a cast that fails
  const automaticNext = useAutomaticNext({
    next,
    handleMediaFileEnded: onEnded,
    handleTimeUpdate,
    savePosition,
  });
  const [isUsingSeekBar, setIsUsingSeekBar] = useState(false);
  const [adapter, setAdapter] = useState<HlsJsAdapter | null>(null);
  const renditionUrlsById = useStreamQualities(adapter);
  const player = castingPlayer(adapter, position);
  const casting = useCasting(CHROME_CAST_SENDER, stream, player, message => {
    toast.error(message);
  });
  useRemoteControl(connection, adapter, player, stream.mediaFileId, onOpenMediaFile);
  useEffect(() => {
    if (errorMessage !== null) {
      connection.close();
    }
  }, [connection, errorMessage]);

  // Whether any load of the stream got to the video, from when on its position means something
  const hasLoaded = useRef(false);
  const [report, setReport] = useState<OpenReport | null>(null);
  // Whether the video stays paused since the User reported a problem, even one that loads meanwhile
  const [staysPaused, setStaysPaused] = useState(false);
  const reportProblem = (
    shown: ShownChoices,
    initialCategory: OpenReport['initialCategory'] = null,
  ) => {
    const showsVideo = (adapter?.readyState ?? 0) >= HTMLMediaElement.HAVE_METADATA;
    adapter?.pause();
    setStaysPaused(true);
    setReport({
      playback: {
        ...(showsVideo ? shown : NOTHING_SHOWN),
        mediaFileId: stream.mediaFileId,
        positionSeconds: hasLoaded.current ? position() : null,
        device: navigator.userAgent,
      },
      initialCategory,
    });
    // The dialog would open behind it
    if (document.fullscreenElement !== null) {
      void document.exitFullscreen();
    }
  };

  // The last moment a browser tells the page about, whether its tab closes or another one shows
  useEffect(() => {
    const saveWhenHidden = () => {
      if (document.visibilityState === 'hidden') {
        savePosition();
      }
    };
    document.addEventListener('visibilitychange', saveWhenHidden);
    return () => {
      document.removeEventListener('visibilitychange', saveWhenHidden);
    };
  }, [savePosition]);

  return (
    <div className="relative size-full">
      {errorMessage !== null ? (
        // Replaces VideoPlayer so the Back button stays clickable and document hotkeys unmount
        <PlayerError
          title={title}
          subtitle={subtitle}
          message={errorMessage}
          onClose={onClose}
          onReportProblem={() => {
            reportProblem(NOTHING_SHOWN, 'player');
          }}
        />
      ) : (
        <I18nProvider locale={i18n.language}>
          {/* A reload plays the same stream again from where it stopped, with a new player */}
          <VideoPlayer key={reloadCount}>
            {/* The browser draws captions raised by the footer's height while the controls show */}
            <videojs.Container
              data-player-container=""
              className="@container/player group/player relative block size-full overflow-hidden bg-black focus-visible:-outline-offset-2 not-data-controls-visible:cursor-none [--media-caption-track-duration:150ms] data-controls-visible:[--media-caption-track-y:calc(--spacing(24)*-1)]"
            >
              <HlsJsVideo
                mediaRef={setAdapter}
                source={{src: stream.url, engine: {hlsJs: {startPosition: startAt}}}}
                preload="metadata"
                autoPlay={!staysPaused}
                playsInline
                className="absolute inset-0 block size-full object-contain"
                onTimeUpdate={event => {
                  handleTimeUpdate(event.currentTarget.currentTime);
                }}
                onPlay={() => {
                  setStaysPaused(false);
                }}
                onPause={savePosition}
                onLoadedMetadata={event => {
                  hasLoaded.current = true;
                  // Without hls.js, the browser plays HLS itself and starts at 0
                  if (adapter?.engine === null) {
                    event.currentTarget.currentTime = startAt;
                  }
                }}
                onEnded={automaticNext.handleEnded}
              />

              <videojs.BufferingIndicator
                data-buffering-indicator=""
                className="pointer-events-none absolute inset-0 z-20 opacity-0 transition-opacity data-visible:opacity-100"
              >
                <PlayerLoader className="size-full" />
              </videojs.BufferingIndicator>

              <videojs.StatusAnnouncer className="sr-only" />

              {casting.connecting !== null ? (
                <CastConnecting
                  label={casting.connecting.label}
                  onCancel={casting.connecting.cancel}
                />
              ) : report === null ? (
                // Not behind the form: the shortcuts would act as the User types in it
                <>
                  <videojs.Gesture type="tap" action="togglePaused" pointer="mouse" />
                  <videojs.Gesture type="tap" action="toggleControls" pointer="touch" />
                  <videojs.Hotkey keys="k" action="togglePaused" target="document" />
                  <videojs.Hotkey keys="Space" action="togglePaused" target="document" />
                  <videojs.Hotkey keys="m" action="toggleMuted" target="document" />
                  <videojs.Hotkey keys="f" action="toggleFullscreen" target="document" />
                  <videojs.Hotkey
                    keys="ArrowLeft"
                    action="seekStep"
                    value={-SKIP_SECONDS}
                    target="document"
                  />
                  <videojs.Hotkey
                    keys="ArrowRight"
                    action="seekStep"
                    value={SKIP_SECONDS}
                    target="document"
                  />

                  <PlayerControls
                    mediaFileId={stream.mediaFileId}
                    title={title}
                    subtitle={subtitle}
                    previous={previous}
                    next={next}
                    renditionUrlsById={renditionUrlsById}
                    onCast={casting.cast}
                    onReportProblem={shown => {
                      reportProblem(shown);
                    }}
                    onSeekBarUseChange={setIsUsingSeekBar}
                    onClose={onClose}
                  />
                </>
              ) : null}

              <PlayerPrompts
                markers={stream.markers}
                automaticNext={automaticNext}
                isHidden={isUsingSeekBar || casting.connecting !== null || report !== null}
              />
            </videojs.Container>

            <PlaybackErrors onError={handleError} />
          </VideoPlayer>
        </I18nProvider>
      )}

      {/* It stays, with what the User wrote, when an error stops the video behind it */}
      {report !== null && (
        <ReportProblemDialog
          {...report}
          onClose={() => {
            setReport(null);
          }}
        />
      )}
    </div>
  );
}

/** Returns the video for casting to control it, and to read what it shows, from what hls.js plays. */
function castingPlayer(adapter: HlsJsAdapter | null, position: () => number): CastingPlayer {
  return {
    snapshot: () => ({
      positionSeconds: position(),
      isPaused: adapter?.paused ?? true,
      ...playingStreams(adapter),
    }),
    pause: () => {
      adapter?.pause();
    },
    play: () => {
      // The browser can refuse, and the video then stays paused
      adapter?.play().catch(() => undefined);
    },
  };
}

/**
 * Returns the tracks and the Quality that hls.js plays. It can't tell without hls.js, nor before the
 * video's metadata, as hls.js only picks the tracks once it has the playlists.
 */
function playingStreams(adapter: HlsJsAdapter | null): PlayingStreams {
  const engine = adapter?.engine ?? null;
  if (adapter === null || engine === null || adapter.readyState < HTMLMediaElement.HAVE_METADATA) {
    return {tracks: null, quality: null};
  }

  // hls.js stays on the last subtitles once Video.js hides them, and for an instant as others show
  const shownTrack = Array.from(adapter.textTracks ?? []).find(track => track.mode === 'showing');
  const subtitles = engine.subtitleTracks.find(track => track.name === shownTrack?.label);
  return {
    tracks: {
      // biome-ignore-start lint/style/useNamingConvention: the API's fields are snake_case
      audio_track_id: playlistName(engine.audioTracks[engine.audioTrack]?.url),
      text_track_id: playlistName(subtitles?.url),
      // biome-ignore-end lint/style/useNamingConvention: the API's fields are snake_case
    },
    // No level for Auto, where hls.js gives -1
    quality: playlistName(engine.levels[engine.manualLevel]?.url[0]),
  };
}

/**
 * Deduplicates same-height re-encoded hls.js levels when the Original is playable in this
 * browser, and tracks each remaining rendition ID's media playlist URL so the Quality menu can
 * label the Original distinctly.
 */
function useStreamQualities(adapter: HlsJsAdapter | null): ReadonlyMap<string, string> {
  const [renditionUrlsById, setRenditionUrlsById] = useState<ReadonlyMap<string, string>>(
    () => new Map(),
  );

  useEffect(() => {
    if (adapter === null) {
      setRenditionUrlsById(new Map());
      return;
    }

    let attachedEngine: Hls | null = null;

    const recordUrls = (engine: Hls) => {
      // @videojs/hlsjs-video identifies each videoRendition by its stringified hls.js level index.
      const nextUrls = new Map<string, string>();
      for (const [index, level] of engine.levels.entries()) {
        const url = level.url[0];
        if (url !== undefined) {
          nextUrls.set(String(index), url);
        }
      }
      setRenditionUrlsById(nextUrls);
    };

    const handleManifestParsed = () => {
      if (attachedEngine === null) {
        return;
      }

      const duplicateIndices = duplicateQualityIndices(
        attachedEngine.levels.map(level => ({
          url: level.url[0],
          height: level.height,
          hasKnownCodec: level.videoCodec !== undefined && level.videoCodec !== '',
        })),
      );
      for (const index of duplicateIndices) {
        attachedEngine.removeLevel(index);
      }
      recordUrls(attachedEngine);
    };

    const handleLevelsUpdated = () => {
      if (attachedEngine !== null) {
        recordUrls(attachedEngine);
      }
    };

    const detachEngine = () => {
      if (attachedEngine === null) {
        return;
      }
      attachedEngine.off(Hls.Events.MANIFEST_PARSED, handleManifestParsed);
      attachedEngine.off(Hls.Events.LEVELS_UPDATED, handleLevelsUpdated);
      attachedEngine = null;
    };

    const attachEngine = () => {
      const engine = adapter.engine;
      if (engine === attachedEngine) {
        return;
      }
      detachEngine();
      if (engine === null) {
        return;
      }

      attachedEngine = engine;
      engine.on(Hls.Events.MANIFEST_PARSED, handleManifestParsed);
      engine.on(Hls.Events.LEVELS_UPDATED, handleLevelsUpdated);
      if (engine.levels.length > 0) {
        handleManifestParsed();
      }
    };

    attachEngine();
    adapter.addEventListener('loadstart', attachEngine);

    return () => {
      adapter.removeEventListener('loadstart', attachEngine);
      detachEngine();
    };
  }, [adapter]);

  return renditionUrlsById;
}

/** The Phoenix-style auto-hiding controls overlay: top header, center transport row, and footer. */
function PlayerControls({
  mediaFileId,
  title,
  subtitle,
  previous,
  next,
  renditionUrlsById,
  onCast,
  onReportProblem,
  onSeekBarUseChange,
  onClose,
}: {
  mediaFileId: string;
  title: string;
  subtitle: string | null;
  previous?: PlaybackMove;
  next?: PlaybackMove;
  renditionUrlsById: ReadonlyMap<string, string>;
  /** Casts to a TV, or null where this browser can't */
  onCast: (() => void) | null;
  onReportProblem: (shown: ShownChoices) => void;
  /** Takes whether the User points at the seek bar or drags it */
  onSeekBarUseChange: (isUsed: boolean) => void;
  onClose: () => void;
}) {
  return (
    <videojs.Controls.Root>
      <videojs.Controls.Group className="group/controls pointer-events-none absolute inset-0 z-30 flex flex-col justify-between bg-linear-to-t from-black/80 via-transparent to-black/80 opacity-0 transition-opacity has-focus-visible:opacity-100 data-visible:opacity-100">
        <PlayerHeader
          title={title}
          subtitle={subtitle}
          onClose={onClose}
          className="group-data-visible/controls:pointer-events-auto"
        >
          <PlayerTopBarActions
            renditionUrlsById={renditionUrlsById}
            onCast={onCast}
            onReportProblem={onReportProblem}
          />
        </PlayerHeader>

        <div className="pointer-events-none flex items-center justify-center">
          <div
            data-interactive=""
            className="flex items-center justify-center gap-related opacity-90 transition-opacity group-has-[[data-buffering-indicator][data-visible]]/player:pointer-events-none! group-has-[[data-buffering-indicator][data-visible]]/player:opacity-0 group-data-visible/controls:pointer-events-auto"
          >
            <videojs.SeekButton
              seconds={-SKIP_SECONDS}
              className={cn(PLAYER_ICON_BUTTON_CLASS, 'relative size-20! sm:size-24!')}
            >
              <icons.RotateCcwIcon className="size-12! sm:size-16!" />
              <span className="absolute mt-1 font-semibold text-xs">{SKIP_SECONDS}</span>
            </videojs.SeekButton>

            <videojs.PlayButton
              className={cn(PLAYER_ICON_BUTTON_CLASS, 'group/play relative size-24! sm:size-28!')}
            >
              <icons.PlayIcon className="hidden size-20! group-data-paused/play:block sm:size-24!" />
              <icons.PauseIcon className="size-20! group-data-paused/play:hidden sm:size-24!" />
            </videojs.PlayButton>

            <videojs.SeekButton
              seconds={SKIP_SECONDS}
              className={cn(PLAYER_ICON_BUTTON_CLASS, 'relative size-20! sm:size-24!')}
            >
              <icons.RotateCwIcon className="size-12! sm:size-16!" />
              <span className="absolute mt-1 font-semibold text-xs">{SKIP_SECONDS}</span>
            </videojs.SeekButton>
          </div>
        </div>

        <footer
          data-interactive=""
          className="flex h-24 flex-col gap-related px-group group-data-visible/controls:pointer-events-auto"
        >
          <SeekBar mediaFileId={mediaFileId} onInteractingChange={onSeekBarUseChange} />

          <div className="grid grid-cols-[1fr_auto_1fr] items-center gap-related">
            {previous !== undefined ? (
              <MoveButton
                move={previous}
                icon={<icons.SkipBackIcon />}
                className="col-start-1 justify-self-start"
              />
            ) : null}

            <div className="col-start-2 flex items-center gap-tight text-sm text-white/90 tabular-nums has-data-unavailable:invisible">
              <videojs.Time.Value type="current" />
              <span className="text-white/60">/</span>
              <videojs.Time.Value type="duration" />
            </div>

            {next !== undefined ? (
              <MoveButton
                move={next}
                icon={<icons.SkipForwardIcon />}
                className="col-start-3 justify-self-end"
              />
            ) : null}
          </div>
        </footer>
      </videojs.Controls.Group>
    </videojs.Controls.Root>
  );
}

/**
 * The button that moves to the previous or next Media File. It's disabled for a TV Show Episode that
 * isn't in the Library, which its tooltip says.
 */
function MoveButton({
  move,
  icon,
  className,
}: {
  move: PlaybackMove;
  icon: ReactNode;
  className: string;
}) {
  const {t} = useTranslation('core');
  const messageId = useId();
  const {name, play, missingEpisodeMessage} = move;

  return (
    // It has the tooltip, as a disabled button gets no pointer
    <span
      title={missingEpisodeMessage ?? undefined}
      className={cn('flex min-w-0 max-w-full', className)}
    >
      <Button
        variant="secondary"
        disabled={play === null}
        onClick={() => {
          play?.();
        }}
        aria-label={t($ => $.core.player.playTarget, {name})}
        aria-describedby={missingEpisodeMessage === null ? undefined : messageId}
        className="min-w-0 max-w-full"
      >
        {icon}
        <span className="truncate">{name}</span>
      </Button>
      {missingEpisodeMessage !== null && (
        <span id={messageId} className="sr-only">
          {missingEpisodeMessage}
        </span>
      )}
    </span>
  );
}

/**
 * The Player's top bar: Back button, titles once the Player has them, and optional right-hand
 * actions.
 */
function PlayerHeader({
  title,
  subtitle = null,
  onClose,
  className,
  children,
}: {
  title?: string;
  subtitle?: string | null;
  onClose: () => void;
  className?: string;
  children?: ReactNode;
}) {
  const {t} = useTranslation('core');

  return (
    <header
      data-interactive=""
      className={cn('flex h-24 items-center gap-related px-related', className)}
    >
      <button
        type="button"
        onClick={onClose}
        aria-label={t($ => $.core.controls.back)}
        title={t($ => $.core.controls.back)}
        className={PLAYER_ICON_BUTTON_CLASS}
      >
        <icons.ArrowLeftIcon />
      </button>

      <div className="min-w-0 flex-1">
        {title !== undefined && (
          <h1 className="truncate font-semibold text-base sm:text-xl">{title}</h1>
        )}
        {subtitle !== null ? <p className="truncate text-sm text-white/70">{subtitle}</p> : null}
      </div>

      {children}
    </header>
  );
}

/**
 * The Player's error screen, keeping the Back button clickable above the centered alert, with Report
 * a problem once the video had opened.
 */
function PlayerError({
  title,
  subtitle,
  message,
  onClose,
  onReportProblem,
}: {
  title?: string;
  subtitle?: string | null;
  message: string;
  onClose: () => void;
  onReportProblem?: () => void;
}) {
  const {t} = useTranslation('core');
  return (
    <div className="relative grid size-full place-items-center">
      <PlayerHeader
        title={title}
        subtitle={subtitle}
        onClose={onClose}
        className="absolute inset-x-0 top-0 z-30"
      />
      <div className="flex flex-col items-center gap-group">
        <p role="alert" className="max-w-panel px-page text-center text-sm text-white/70">
          {message}
        </p>
        {onReportProblem && (
          <Button variant="secondary" onClick={onReportProblem}>
            <icons.FlagIcon />
            {t($ => $.core.reportProblem.title)}
          </Button>
        )}
      </div>
    </div>
  );
}

/** The screen in place of the video once the User plays in another Player, with a way back home. */
function PlayingElsewhere() {
  const {t} = useTranslation('core');

  return (
    <div role="alert" className="grid size-full place-items-center px-page">
      <Empty className="max-w-panel flex-none border-0 bg-transparent">
        <EmptyHeader>
          <EmptyMedia variant="icon">
            <icons.MonitorPlayIcon />
          </EmptyMedia>
          <EmptyTitle>{t($ => $.core.player.playingElsewhere)}</EmptyTitle>
          <EmptyDescription>{t($ => $.core.player.playingElsewhereDescription)}</EmptyDescription>
        </EmptyHeader>
        <EmptyContent>
          {/* Replaces the Player's page: Back would play here again */}
          <Link to="/" replace className={buttonVariants()}>
            {t($ => $.core.player.backHome)}
          </Link>
        </EmptyContent>
      </Empty>
    </div>
  );
}

/** The cover of the paused video while the TV takes over, in place of the controls. */
function CastConnecting({label, onCancel}: {label: string; onCancel: () => void}) {
  const {t} = useTranslation('core');

  return (
    <div role="status" className="absolute inset-0 z-50 grid place-items-center bg-scrim px-page">
      <Empty className="max-w-panel flex-none border-0 bg-transparent">
        <EmptyHeader>
          <EmptyMedia variant="icon">
            <icons.LoaderCircleIcon className="motion-safe:animate-spin" />
          </EmptyMedia>
          <EmptyTitle>{label}</EmptyTitle>
        </EmptyHeader>
        <EmptyContent>
          <Button variant="secondary" onClick={onCancel}>
            {t($ => $.core.controls.cancel)}
          </Button>
        </EmptyContent>
      </Empty>
    </div>
  );
}

/** Centered spinner shown while the Playback loads or the video buffers. */
function PlayerLoader({className}: {className?: string}) {
  return (
    <div
      className={cn('pointer-events-none grid place-items-center', className)}
      aria-hidden="true"
    >
      <div className="grid size-24 place-items-center rounded-full bg-black/60 backdrop-blur-sm">
        <icons.LoaderCircleIcon className="size-14 animate-spin text-white/90" />
      </div>
    </div>
  );
}

/** The errors that stop the video, which the Player reloads the stream after, then gives up on. */
function PlaybackErrors({onError}: {onError: () => void}) {
  const error = videojs.usePlayer(videojs.selectError)?.error ?? null;

  useEffect(() => {
    if (error !== null) {
      onError();
    }
  }, [error, onError]);

  return null;
}
