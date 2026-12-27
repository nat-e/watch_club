import {Radio} from '@base-ui/react/radio';
import {RadioGroup} from '@base-ui/react/radio-group';
import type {Content, Media} from '@watchclub/api';
import {type MediaGroup, useEpisodeDetails, useEpisodes} from '@watchclub/core/contents/media';
import {
  useEpisodeWatchedPercent,
  useMarkEpisodeWatched,
  useMarkSeasonWatched,
} from '@watchclub/core/watch-progress/watch-progress';
import {cn} from 'cn';
import {
  DownloadIcon,
  ImageIcon,
  ListVideoIcon,
  LoaderCircleIcon,
  PlayIcon,
  TriangleAlertIcon,
} from 'lucide-react';
import {useTranslation} from 'react-i18next';
import {toast} from 'sonner';
import {RoundAction} from '@/components/contents/round-action';
import {SizedImage} from '@/components/contents/sized-image';
import {WatchedIcon} from '@/components/contents/watched-icon';
import {WatchedPercentBar} from '@/components/contents/watched-percent-bar';
import {DownloadButton} from '@/components/library/download-button';
import {PlayButton} from '@/components/playback/play-button';
import {ScrollRow} from '@/components/scroll-row';
import {Button} from '@/components/ui/button';
import {
  Dialog,
  DialogContent,
  DialogHeader,
  DialogTitle,
  DialogTrigger,
} from '@/components/ui/dialog';
import {Empty, EmptyDescription, EmptyHeader, EmptyMedia} from '@/components/ui/empty';
import {Skeleton} from '@/components/ui/skeleton';
import {toggleVariants} from '@/components/ui/toggle';

/**
 * The Episodes action of a TV Show, which opens its TV Show Episodes by season, over the whole
 * screen on phones. They load when it opens.
 */
export function EpisodesDialog({content}: {content: Content}) {
  const {t} = useTranslation('core');
  return (
    <Dialog>
      <DialogTrigger
        render={<RoundAction label={t($ => $.core.contents.episodes)} icon={<ListVideoIcon />} />}
      />
      {/* Padded with the page's margins, which the seasons' row runs into. Over the whole screen on
          phones, where `!` beats the dialog's own width */}
      <DialogContent className="flex max-h-[calc(100dvh-4rem)] flex-col gap-0 p-0 md:max-w-2xl max-md:h-dvh max-md:max-h-dvh max-md:max-w-none! max-md:rounded-none max-md:border-0">
        <DialogHeader className="py-6 pr-14 pl-page">
          <DialogTitle className="text-lg">{content.title}</DialogTitle>
        </DialogHeader>
        {/* Only the Episodes scroll, under the title. A container for the rows' breakpoints */}
        <div className="@container flex min-h-0 flex-1 flex-col gap-4 overflow-y-auto px-page pb-6">
          <Episodes tvShowId={content.id} />
        </div>
      </DialogContent>
    </Dialog>
  );
}

/** The TV Show's Episodes of the season the User picks, the first one at first. */
function Episodes({tvShowId}: {tvShowId: string}) {
  const {t} = useTranslation('core');
  const {status, seasons, season, pickSeason, retry} = useEpisodes(tvShowId);

  if (status === 'loading') {
    return <EpisodesSkeleton />;
  }
  if (status === 'failed') {
    return (
      <Empty className="p-6">
        <EmptyHeader>
          <EmptyMedia variant="icon">
            <TriangleAlertIcon />
          </EmptyMedia>
          <EmptyDescription>{t($ => $.core.errors.somethingWentWrong)}</EmptyDescription>
        </EmptyHeader>
        <Button variant="secondary" size="sm" onClick={retry}>
          {t($ => $.core.controls.tryAgain)}
        </Button>
      </Empty>
    );
  }
  if (!season) {
    return null;
  }
  const seasonName = (number: number) => t($ => $.core.episodes.season, {number});
  return (
    <>
      <div className="flex flex-col gap-2">
        {seasons.length > 1 ? (
          <RadioGroup
            aria-label={t($ => $.core.contents.episodes)}
            value={season.number}
            onValueChange={number => {
              pickSeason(number);
            }}
          >
            <ScrollRow variant="chips">
              {seasons.map(each => (
                <Radio.Root
                  key={each.number}
                  value={each.number}
                  // `cn` lets the pill's classes replace the toggle's defaults
                  className={cn(toggleVariants({variant: 'pill', size: 'sm'}))}
                >
                  {seasonName(each.number)}
                </Radio.Root>
              ))}
            </ScrollRow>
          </RadioGroup>
        ) : (
          <span className="text-sm font-semibold">{seasonName(season.number)}</span>
        )}
        <SeasonCheck tvShowId={tvShowId} season={season} />
      </div>
      <ol className="flex flex-col">
        {season.media.map(episode => (
          <EpisodeRow key={episode.id} tvShowId={tvShowId} episode={episode} />
        ))}
      </ol>
    </>
  );
}

/** The check that marks the season as watched or not, disabled while none of its Episodes is out. */
function SeasonCheck({tvShowId, season}: {tvShowId: string; season: MediaGroup}) {
  const {isWatched, label, actionLabel, toggle} = useMarkSeasonWatched(
    tvShowId,
    season,
    message => {
      toast.error(message);
    },
  );
  return (
    // Its label says its state, so it has no `aria-pressed`
    <Button
      variant="ghost"
      size="sm"
      title={actionLabel}
      disabled={toggle === null}
      onClick={() => {
        toggle?.();
      }}
      // Its circle sits above the Episodes' ones
      className="self-end pr-related!"
    >
      {label}
      <WatchedIcon isWatched={isWatched} />
    </Button>
  );
}

/** The check that marks the Episode as watched or not. */
function EpisodeCheck({tvShowId, episode}: {tvShowId: string; episode: Media}) {
  const {isWatched, label, actionLabel, toggle} = useMarkEpisodeWatched(
    tvShowId,
    episode,
    message => {
      toast.error(message);
    },
  );
  return (
    <Button
      variant="ghost"
      size="icon"
      title={actionLabel}
      aria-pressed={isWatched}
      aria-label={label}
      disabled={toggle === null}
      onClick={() => {
        toggle?.();
      }}
    >
      <WatchedIcon isWatched={isWatched} />
    </Button>
  );
}

/**
 * A TV Show Episode: its still, with Play once it's in the Library and how far the User got, its
 * number, title, runtime and when it comes out, the watched check once it's out, and Download once
 * it's in the Library. The still is grey before it comes out. Its overview would crowd the list.
 */
function EpisodeRow({tvShowId, episode}: {tvShowId: string; episode: Media}) {
  const {t} = useTranslation('core');
  const details = useEpisodeDetails(episode);
  const watched = useEpisodeWatchedPercent(tvShowId, episode.id);
  // The labels name the Episode by its number in its season, as its row shows it
  const {number} = details;
  const playLabel = watched
    ? t($ => $.core.episodes.resumeEpisode, {number})
    : t($ => $.core.episodes.playEpisode, {number});
  return (
    <li className="flex items-start gap-4 py-2">
      <div
        className={cn(
          'relative flex aspect-video w-28 shrink-0 items-center justify-center overflow-hidden rounded-md bg-background text-muted-foreground @md:w-40',
          !details.isOut && 'opacity-60 grayscale',
        )}
      >
        {episode.image ? (
          <SizedImage
            image={episode.image}
            width={160}
            className="absolute inset-0 size-full object-cover"
          />
        ) : (
          <ImageIcon className="size-1/4" />
        )}
        {details.canPlay && (
          <PlayButton
            mediaId={episode.id}
            render={({press, isLoading}) => (
              <Button
                size="icon"
                emphasis
                aria-label={playLabel}
                aria-busy={isLoading}
                title={playLabel}
                className="absolute rounded-full"
                onClick={press}
              >
                {isLoading ? (
                  <LoaderCircleIcon className="motion-safe:animate-spin" />
                ) : (
                  <PlayIcon />
                )}
              </Button>
            )}
          />
        )}
        {watched && <WatchedPercentBar watched={watched} />}
      </div>
      <div className="flex min-w-0 flex-1 flex-col gap-1">
        <span>
          <span className="font-semibold">{details.code}</span>
          {/* i18next-instrument-ignore: a separator, the same in every language */}
          {episode.title && <span> · {episode.title}</span>}
        </span>
        {(details.runtime || details.releaseNote) && (
          <span className="flex flex-wrap gap-x-2 text-xs text-muted-foreground">
            {details.runtime && <span>{details.runtime}</span>}
            {details.releaseNote && <span className="font-semibold">{details.releaseNote}</span>}
          </span>
        )}
      </div>
      {/* As wide without its buttons, so the rows' texts line up */}
      <div className="flex w-9 shrink-0 flex-col">
        {details.isOut && <EpisodeCheck tvShowId={tvShowId} episode={episode} />}
        {details.canPlay && <EpisodeDownload mediaId={episode.id} number={number} />}
      </div>
    </li>
  );
}

/** The icon that downloads the Episode with this number in its season. */
function EpisodeDownload({mediaId, number}: {mediaId: string; number: number}) {
  const {t} = useTranslation('core');
  const label = t($ => $.core.downloads.downloadEpisode, {number});
  return (
    <DownloadButton
      mediaId={mediaId}
      render={({press, isLoading}) => (
        <Button
          variant="ghost"
          size="icon"
          title={label}
          aria-label={label}
          aria-busy={isLoading}
          onClick={press}
          className="text-muted-foreground"
        >
          {isLoading ? <LoaderCircleIcon className="motion-safe:animate-spin" /> : <DownloadIcon />}
        </Button>
      )}
    />
  );
}

/** The rows that show while the Episodes load. */
function EpisodesSkeleton() {
  return (
    <div className="flex flex-col" aria-hidden="true">
      {[0, 1, 2, 3].map(row => (
        <div key={row} className="flex items-start gap-4 py-2">
          <Skeleton className="aspect-video w-28 rounded-md @md:w-40" />
          <span className="flex flex-1 flex-col gap-2">
            <Skeleton className="h-3 w-1/2 rounded-full" />
            <Skeleton className="h-3 w-1/4 rounded-full" />
          </span>
        </div>
      ))}
    </div>
  );
}
