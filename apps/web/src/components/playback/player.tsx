import {selectError, usePlayer} from '@videojs/react';
import {I18nProvider} from '@videojs/react/i18n';
import {HlsJsVideo} from '@videojs/react/media/hlsjs-video';
import {VideoPlayer, VideoSkin} from '@videojs/react/video';
import '@videojs/react/video/skin.css';
import {usePlayerPlayback, useStreamRetry} from '@watchclub/core/playback/player';
import {ArrowLeftIcon, SkipBackIcon, SkipForwardIcon} from 'lucide-react';
import {type ReactNode, useEffect} from 'react';
import {useTranslation} from 'react-i18next';
import {Button} from '@/components/ui/button';

/**
 * The Player, where a User watches a Media: the video, Video.js's controls with its audio and
 * subtitle menus, and a bar with Back and the titles. When an error stops it, it reloads the
 * stream once from where it stopped, then shows the error.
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

  return (
    <div className="relative flex h-dvh w-full flex-col bg-black text-white">
      {playback.stream.status === 'ready' ? (
        // A new player for each Media File, which starts it on its own tracks
        <Stream
          key={playback.stream.mediaFileId}
          streamUrl={playback.stream.url}
          onEnded={playback.handleMediaFileEnded}
        />
      ) : (
        <p className="flex flex-1 items-center justify-center px-group text-center text-sm text-white/70">
          {playback.stream.status === 'failed'
            ? playback.stream.message
            : t($ => $.core.contents.loading)}
        </p>
      )}

      <header className="pointer-events-none absolute inset-x-0 top-0 z-10 flex items-center gap-related bg-gradient-to-b from-black/70 to-transparent p-group">
        <PlayerBarButton label={t($ => $.core.controls.back)} onClick={onClose}>
          <ArrowLeftIcon />
        </PlayerBarButton>
        <div className="min-w-0 flex-1">
          <h1 className="truncate font-semibold text-base sm:text-xl">{playback.title}</h1>
          {playback.subtitle === null ? null : (
            <p className="truncate text-sm text-white/70">{playback.subtitle}</p>
          )}
        </div>

        {/* The moves to the Parts and TV Show Episodes around, which only show where they lead */}
        {playback.previous && (
          <PlayerBarButton
            label={t($ => $.core.player.playTarget, {name: playback.previous.name})}
            onClick={playback.previous.play}
          >
            <SkipBackIcon />
          </PlayerBarButton>
        )}
        {playback.next && (
          <PlayerBarButton
            label={t($ => $.core.player.playTarget, {name: playback.next.name})}
            onClick={playback.next.play}
          >
            <SkipForwardIcon />
          </PlayerBarButton>
        )}
      </header>
    </div>
  );
}

/** A round button of the Player's bar, over the video, such as Back, previous and next. */
function PlayerBarButton({
  label,
  onClick,
  children,
}: {
  label: string;
  onClick: () => void;
  children: ReactNode;
}) {
  return (
    <Button
      variant="ghost"
      size="icon"
      aria-label={label}
      title={label}
      onClick={onClick}
      className="pointer-events-auto rounded-full text-white hover:bg-white/20 hover:text-white"
    >
      {children}
    </Button>
  );
}

/** The video itself, which Video.js plays from the Media File's master playlist with hls.js. */
function Stream({streamUrl, onEnded}: {streamUrl: string; onEnded: () => void}) {
  // A reload plays the same stream again from where it stopped, with a new player
  const retry = useStreamRetry();

  return (
    <>
      {/* Video.js names its own controls in the language of the page, which the User's Locale sets */}
      <I18nProvider>
        <VideoPlayer key={retry.count}>
          <VideoSkin className="h-full w-full flex-1">
            <HlsJsVideo
              src={streamUrl}
              autoPlay
              playsInline
              className="h-full w-full"
              onTimeUpdate={event => {
                retry.handleProgress(event.currentTarget.currentTime);
              }}
              onLoadedMetadata={event => {
                if (retry.resumeAt > 0) {
                  event.currentTarget.currentTime = retry.resumeAt;
                }
              }}
              onEnded={onEnded}
            />
          </VideoSkin>
          <PlaybackErrors onError={retry.handleError} />
        </VideoPlayer>
      </I18nProvider>

      {retry.errorMessage !== null ? (
        <p
          role="alert"
          className="absolute inset-x-0 bottom-24 z-10 px-group text-center text-sm text-white"
        >
          {retry.errorMessage}
        </p>
      ) : null}
    </>
  );
}

/** The errors that stop the video, which the Player reloads the stream after, then gives up on. */
function PlaybackErrors({onError}: {onError: () => void}) {
  const error = usePlayer(selectError)?.error ?? null;

  useEffect(() => {
    if (error !== null) {
      onError();
    }
  }, [error, onError]);

  return null;
}
