import {Radio} from '@base-ui/react/radio';
import {RadioGroup} from '@base-ui/react/radio-group';
import type {MediaFile, SearchResult} from '@watchclub/api';
import {episodeCode} from '@watchclub/core/contents/media';
import {
  type MatchSearch,
  type MatchToContent,
  mediaFileFacts,
  useMatchSearch,
  useMatchToContent,
} from '@watchclub/core/library/media-files';
import {cn} from 'cn';
import {ArrowLeftIcon, ChevronRightIcon, SearchIcon, TriangleAlertIcon} from 'lucide-react';
import {useId, useState} from 'react';
import {useTranslation} from 'react-i18next';
import {toast} from 'sonner';
import {SearchResultSummary, SearchStatus} from '@/components/contents/search-results';
import {LoadMore} from '@/components/load-more';
import {ScrollRow} from '@/components/scroll-row';
import {Button} from '@/components/ui/button';
import {Checkbox} from '@/components/ui/checkbox';
import {
  Dialog,
  DialogClose,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from '@/components/ui/dialog';
import {Empty, EmptyDescription, EmptyHeader, EmptyMedia} from '@/components/ui/empty';
import {InputGroup, InputGroupAddon, InputGroupInput} from '@/components/ui/input-group';
import {Skeleton} from '@/components/ui/skeleton';
import {toggleVariants} from '@/components/ui/toggle';

/**
 * The dialog that matches a Media File by hand, as in the Phoenix app: the Instance Administrator
 * searches the Metadata Provider of its Media Type, picks a Content, ticks the TV Show Episodes the
 * file holds, and matches. Back returns to the search as it was. Over the whole screen on phones.
 */
export function MatchMediaFileDialog({
  mediaFile,
  open,
  onOpenChange,
}: {
  mediaFile: MediaFile;
  open: boolean;
  onOpenChange: (open: boolean) => void;
}) {
  const {t, i18n} = useTranslation('web');
  const {fileName} = mediaFileFacts(mediaFile, i18n.language);
  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      {/* Over the whole screen on phones, where `!` beats the dialog's own width */}
      <DialogContent className="flex h-[min(44rem,calc(100dvh-4rem))] flex-col gap-4 md:max-w-xl max-md:h-dvh max-md:max-h-dvh max-md:max-w-none! max-md:rounded-none max-md:border-0">
        <DialogHeader className="pr-8">
          <DialogTitle className="text-lg">
            {mediaFile.content
              ? t($ => $.web.mediaBrowser.rematch)
              : t($ => $.web.mediaBrowser.match)}
          </DialogTitle>
          <DialogDescription className="break-all">{fileName}</DialogDescription>
        </DialogHeader>
        {/* In the dialog's content, so that each opening starts with a new search */}
        <MatchSteps
          mediaFile={mediaFile}
          onMatched={() => {
            onOpenChange(false);
          }}
        />
      </DialogContent>
    </Dialog>
  );
}

/** The search, then the Media of the Content picked among its results. */
function MatchSteps({mediaFile, onMatched}: {mediaFile: MediaFile; onMatched: () => void}) {
  // Here, so that Back finds the search as it was
  const matchSearch = useMatchSearch(mediaFile);
  const [picked, setPicked] = useState<SearchResult | null>(null);
  if (picked) {
    return (
      <PickedContent
        // Each Content starts with its own selection
        key={`${picked.content_type}/${picked.external_id}`}
        mediaFile={mediaFile}
        picked={picked}
        onBack={() => {
          setPicked(null);
        }}
        onMatched={onMatched}
      />
    );
  }
  return (
    <ContentSearch matchSearch={matchSearch} mediaType={mediaFile.media_type} onPick={setPicked} />
  );
}

/** The search for the file's Content, whose results each open their Media. */
function ContentSearch({
  matchSearch,
  mediaType,
  onPick,
}: {
  matchSearch: MatchSearch;
  mediaType: MediaFile['media_type'];
  onPick: (result: SearchResult) => void;
}) {
  const {t} = useTranslation(['web', 'core']);
  const {text, setText, query, scope, search} = matchSearch;
  const texts = useMatchSearchTexts();
  return (
    <>
      <InputGroup>
        <InputGroupAddon>
          <SearchIcon />
        </InputGroupAddon>
        <InputGroupInput
          type="search"
          value={text}
          onChange={event => {
            setText(event.target.value);
          }}
          placeholder={texts[mediaType].placeholder}
          aria-label={t($ => $.core.search.search)}
          autoComplete="off"
          autoFocus
        />
      </InputGroup>
      <div className="-mx-2 min-h-0 flex-1 overflow-y-auto px-2">
        {search.status === 'idle' ? (
          <p className="p-6 text-center text-sm text-balance text-muted-foreground">
            {texts[mediaType].hint}
          </p>
        ) : (
          <SearchStatus
            status={search.status}
            scope={scope}
            query={query}
            count={search.results.length}
            retry={search.retry}
          />
        )}
        {search.results.length > 0 && (
          <ul className="flex flex-col">
            {search.results.map(result => (
              <li key={`${result.content_type}/${result.external_id}`}>
                <button
                  type="button"
                  onClick={() => {
                    onPick(result);
                  }}
                  className="flex w-full items-center gap-4 rounded-md p-2 text-start transition-colors outline-none hover:bg-accent focus-visible:ring-2 focus-visible:ring-focus-ring"
                >
                  <SearchResultSummary result={result} />
                  <ChevronRightIcon className="size-4 shrink-0 text-subtle-foreground" />
                </button>
              </li>
            ))}
          </ul>
        )}
        {/* Also when the first pages have none of the file's Content Type, as a search for Movies
            also finds TV Shows */}
        {search.hasMore && <LoadMore loadMore={search.loadMore} loadedPages={search.loadedPages} />}
      </div>
      <DialogFooter>
        <DialogClose render={<Button variant="secondary" />}>
          {t($ => $.core.controls.cancel)}
        </DialogClose>
      </DialogFooter>
    </>
  );
}

/** The texts of a match search for each Media Type: the field's placeholder, and its hint. */
function useMatchSearchTexts(): Record<
  MediaFile['media_type'],
  {placeholder: string; hint: string}
> {
  const {t} = useTranslation('web');
  return {
    movie: {
      placeholder: t($ => $.web.mediaBrowser.searchTitle, {context: 'movie'}),
      hint: t($ => $.web.mediaBrowser.searchHint, {context: 'movie'}),
    },
    // biome-ignore-start lint/style/useNamingConvention: the API's Media Types are snake_case
    tv_show_episode: {
      placeholder: t($ => $.web.mediaBrowser.searchTitle, {context: 'tvShowEpisode'}),
      hint: t($ => $.web.mediaBrowser.searchHint, {context: 'tvShowEpisode'}),
    },
    sports_event: {
      placeholder: t($ => $.web.mediaBrowser.searchTitle, {context: 'sportsEvent'}),
      hint: t($ => $.web.mediaBrowser.searchHint, {context: 'sportsEvent'}),
    },
    // biome-ignore-end lint/style/useNamingConvention: the API's Media Types are snake_case
    ebook: {
      placeholder: t($ => $.web.mediaBrowser.searchTitle, {context: 'ebook'}),
      hint: t($ => $.web.mediaBrowser.searchHint, {context: 'ebook'}),
    },
  };
}

/**
 * The picked Content, with its TV Show Episodes to tick when it's a TV Show, then Match. A Content
 * with one Media, such as a Movie, has nothing to tick.
 */
function PickedContent({
  mediaFile,
  picked,
  onBack,
  onMatched,
}: {
  mediaFile: MediaFile;
  picked: SearchResult;
  onBack: () => void;
  onMatched: () => void;
}) {
  const {t} = useTranslation(['web', 'core']);
  const matching = useMatchToContent(mediaFile, picked);

  async function match() {
    try {
      await matching.match();
    } catch {
      toast.error(t($ => $.web.mediaBrowser.matchFailed));
      return;
    }
    toast.success(t($ => $.web.mediaBrowser.matched, {title: picked.title}));
    onMatched();
  }

  return (
    <>
      <div className="flex items-center gap-4 p-2">
        <SearchResultSummary result={picked} />
      </div>
      <div className="-mx-2 min-h-0 flex-1 overflow-y-auto px-2">
        <PickedMedia matching={matching} contentType={picked.content_type} />
      </div>
      <DialogFooter>
        <Button variant="secondary" onClick={onBack} className="sm:mr-auto">
          <ArrowLeftIcon />
          {t($ => $.core.controls.back)}
        </Button>
        <DialogClose render={<Button variant="secondary" />}>
          {t($ => $.core.controls.cancel)}
        </DialogClose>
        <Button
          disabled={!matching.canMatch || matching.isMatching}
          onClick={() => {
            void match();
          }}
        >
          {t($ => $.web.mediaBrowser.match)}
        </Button>
      </DialogFooter>
    </>
  );
}

/**
 * The Content's TV Show Episodes to tick, or the rows that show while they load, or the failure to
 * load them.
 */
function PickedMedia({
  matching,
  contentType,
}: {
  matching: MatchToContent;
  contentType: SearchResult['content_type'];
}) {
  const {t} = useTranslation(['web', 'core']);
  const loadFailures: Record<SearchResult['content_type'], string> = {
    movie: t($ => $.core.contents.loadFailed, {context: 'movie'}),
    // biome-ignore lint/style/useNamingConvention: the API's Content Types are snake_case
    tv_show: t($ => $.web.mediaBrowser.episodesFailed),
    // biome-ignore lint/style/useNamingConvention: the API's Content Types are snake_case
    sports_event: t($ => $.core.contents.loadFailed, {context: 'sportsEvent'}),
    book: t($ => $.core.contents.loadFailed, {context: 'book'}),
  };
  switch (matching.status) {
    case 'loading':
      return (
        <div className="flex flex-col" aria-hidden="true">
          {[0, 1, 2, 3].map(row => (
            <div key={row} className="flex flex-col gap-2 p-2">
              <Skeleton className="h-3 w-1/2 rounded-full" />
              <Skeleton className="h-3 w-1/4 rounded-full" />
            </div>
          ))}
        </div>
      );
    case 'failed':
      return (
        <Empty className="border-0 p-6">
          <EmptyHeader>
            <EmptyMedia variant="icon">
              <TriangleAlertIcon />
            </EmptyMedia>
            <EmptyDescription>{loadFailures[contentType]}</EmptyDescription>
          </EmptyHeader>
          <Button variant="secondary" size="sm" onClick={matching.retry}>
            {t($ => $.core.controls.tryAgain)}
          </Button>
        </Empty>
      );
    case 'done':
      break;
  }
  if (matching.content?.content_type !== 'tv_show') {
    return null;
  }
  if (!matching.season) {
    return (
      <p className="p-6 text-center text-sm text-muted-foreground">
        {t($ => $.web.mediaBrowser.noEpisodes)}
      </p>
    );
  }
  return <EpisodePicker matching={matching} />;
}

/** A TV Show's seasons, then the Episodes of the one shown, which the file holds when ticked. */
function EpisodePicker({matching}: {matching: MatchToContent}) {
  const {t} = useTranslation(['web', 'core']);
  const checkboxIdPrefix = useId();
  const {seasons, season, pickSeason, selectedMediaIds, toggleMedia} = matching;
  if (!season) {
    return null;
  }
  const seasonName = (number: number) => t($ => $.core.episodes.season, {number});
  return (
    <div className="flex flex-col gap-3">
      {seasons.length > 1 ? (
        <RadioGroup
          aria-label={t($ => $.web.mediaBrowser.seasons)}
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
      <ol className="flex flex-col">
        {season.media.map(episode => {
          const id = `${checkboxIdPrefix}-${episode.id}`;
          return (
            <li key={episode.id}>
              <label
                htmlFor={id}
                className="flex cursor-pointer items-center gap-3 rounded-md p-2 hover:bg-accent"
              >
                <span className="min-w-0 flex-1 truncate">
                  <span className="font-semibold">{episodeCode(episode)}</span>
                  {/* i18next-instrument-ignore: a separator, the same in every language */}
                  {episode.title && <span> · {episode.title}</span>}
                </span>
                <Checkbox
                  id={id}
                  checked={selectedMediaIds.has(episode.id)}
                  onCheckedChange={() => {
                    toggleMedia(episode.id);
                  }}
                />
              </label>
            </li>
          );
        })}
      </ol>
    </div>
  );
}
