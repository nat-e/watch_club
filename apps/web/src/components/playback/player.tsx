import {selectError, usePlayer} from '@videojs/react';
import {HlsJsVideo} from '@videojs/react/media/hlsjs-video';
import {VideoPlayer, VideoSkin} from '@videojs/react/video';
import '@videojs/react/video/skin.css';
import {usePlayerPlayback} from '@watchclub/core/playback/player';
import {ArrowLeftIcon} from 'lucide-react';
import {useCallback, useEffect, useRef, useState} from 'react';
import {useTranslation} from 'react-i18next';
import {Button} from '@/components/ui/button';

/**
 * The Player, where a User watches a Media: the video, Video.js's controls with its audio menu, and
 * a bar with Back and the titles. When an error stops it, it reloads the stream once from where it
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
  const {t} = useTranslation('core');
  const playback = usePlayerPlayback(mediaId, {openMedia: onOpenMedia, close: onClose});

  return (
    <div className="relative flex h-dvh w-full flex-col bg-black text-white">
      {playback.streamUrl === undefined ? (
        <p className="flex flex-1 items-center justify-center px-group text-center text-sm text-white/70">
          {playback.status === 'failed' ? playback.errorMessage : t($ => $.core.player.loading)}
        </p>
      ) : (
        <Stream
          streamUrl={playback.streamUrl}
          errorMessage={playback.errorMessage}
          onEnded={playback.handleMediaFileEnded}
        />
      )}

      <header className="pointer-events-none absolute inset-x-0 top-0 z-10 flex items-center gap-related bg-gradient-to-b from-black/70 to-transparent p-group">
        <Button
          variant="ghost"
          size="icon"
          aria-label={t($ => $.core.player.back)}
          onClick={onClose}
          className="pointer-events-auto rounded-full text-white hover:bg-white/20 hover:text-white"
        >
          <ArrowLeftIcon />
        </Button>
        <div className="min-w-0">
          <h1 className="truncate font-semibold text-base sm:text-xl">{playback.title}</h1>
          {playback.subtitle !== null && (
            <p className="truncate text-sm text-white/70">{playback.subtitle}</p>
          )}
        </div>
      </header>
    </div>
  );
}

/** The video itself, which Video.js plays from the Media File's master playlist with hls.js. */
function Stream({
  streamUrl,
  errorMessage,
  onEnded,
}: {
  streamUrl: string;
  errorMessage: string;
  onEnded: () => void;
}) {
  // A reload plays the same stream again from where it stopped, with a new player
  const [reloads, setReloads] = useState(0);
  const [hasFailed, setHasFailed] = useState(false);
  const resumeAt = useRef(0);

  const handleError = useCallback(() => {
    if (reloads > 0) {
      setHasFailed(true);
      return;
    }
    setReloads(reload => reload + 1);
  }, [reloads]);

  return (
    <>
      <VideoPlayer key={reloads}>
        <VideoSkin className="h-full w-full flex-1">
          <HlsJsVideo
            src={streamUrl}
            autoPlay
            playsInline
            className="h-full w-full"
            onTimeUpdate={event => {
              resumeAt.current = event.currentTarget.currentTime;
            }}
            onLoadedMetadata={event => {
              if (resumeAt.current > 0) {
                event.currentTarget.currentTime = resumeAt.current;
              }
            }}
            onEnded={onEnded}
          />
        </VideoSkin>
        <PlaybackErrors onError={handleError} />
      </VideoPlayer>

      {hasFailed && (
        <p
          role="alert"
          className="absolute inset-x-0 bottom-24 z-10 px-group text-center text-sm text-white"
        >
          {errorMessage}
        </p>
      )}
    </>
  );
}

/** Tells the Player when an error stops the video, so that it reloads the stream or gives up. */
function PlaybackErrors({onError}: {onError: () => void}) {
  const error = usePlayer(selectError)?.error;

  useEffect(() => {
    if (error) {
      onError();
    }
  }, [error, onError]);

  return null;
}
