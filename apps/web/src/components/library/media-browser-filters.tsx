import {Radio} from '@base-ui/react/radio';
import {RadioGroup} from '@base-ui/react/radio-group';
import {useSuspenseQuery} from '@tanstack/react-query';
import {useTypedQuery} from '@watchclub/core/contents/search';
import {
  changeFilters,
  type MediaBrowserQuery,
  type MediaFileFilters,
} from '@watchclub/core/library/media-files';
import {sourceLabels, sourcesQuery} from '@watchclub/core/sources/sources';
import {cn} from 'cn';
import {FileQuestionIcon, SearchIcon} from 'lucide-react';
import {useEffect, useEffectEvent, useState} from 'react';
import {useTranslation} from 'react-i18next';
import {ScrollRow} from '@/components/scroll-row';
import {SourceTypeIcon} from '@/components/sources/source-type-icon';
import {useMediaTypeNames, useSourceTypeTexts} from '@/components/sources/texts';
import {InputGroup, InputGroupAddon, InputGroupInput} from '@/components/ui/input-group';
import {Toggle, toggleVariants} from '@/components/ui/toggle';
import {Tooltip, TooltipContent, TooltipTrigger} from '@/components/ui/tooltip';

/** The Source filter's choice that keeps every Source's files */
const ALL_SOURCES = 'all';

/**
 * The Media Browser's search, then its filters: a Source, and the Unmatched files, with their count
 * among the files the other filters keep. Each change shows the first page.
 */
export function MediaBrowserFilters({
  query,
  unmatchedCount,
  onQueryChange,
}: {
  query: MediaBrowserQuery;
  /** The Unmatched files the search and the Source filter keep, once they're counted */
  unmatchedCount?: number;
  onQueryChange: (query: MediaBrowserQuery) => void;
}) {
  const {t, i18n} = useTranslation('web');
  const filter = (filters: Partial<MediaFileFilters>) => {
    onQueryChange(changeFilters(query, filters));
  };

  return (
    <div className="flex flex-col gap-4">
      <SearchInput
        search={query.search}
        onSearch={search => {
          if (search !== query.search) {
            filter({search});
          }
        }}
      />
      {/* The Sources scroll, and the Unmatched chip follows them, or goes under them when narrow */}
      <div className="@container">
        <div className="flex min-w-0 flex-wrap items-center gap-2">
          <SourceChips
            sourceId={query.sourceId}
            onSourceIdChange={sourceId => {
              filter({sourceId});
            }}
          />
          <span aria-hidden="true" className="h-6 w-px shrink-0 bg-border @max-md:hidden" />
          <Toggle
            variant="chip"
            size="sm"
            pressed={query.unmatched}
            className="shrink-0"
            onPressedChange={unmatched => {
              filter({unmatched});
            }}
          >
            <FileQuestionIcon />
            {t($ => $.web.mediaBrowser.unmatched)}
            {unmatchedCount !== undefined && (
              <span className="font-normal tabular-nums">
                {unmatchedCount.toLocaleString(i18n.language)}
              </span>
            )}
          </Toggle>
        </div>
      </div>
    </div>
  );
}

/**
 * The search of the files' paths and titles, which searches once the Instance Administrator pauses
 * typing, and shows the search again when it changes elsewhere, such as on Back.
 */
function SearchInput({search, onSearch}: {search: string; onSearch: (search: string) => void}) {
  const {t} = useTranslation('web');
  const [text, setText] = useState(search);
  const typed = useTypedQuery(text);
  const [shownSearch, setShownSearch] = useState(search);
  if (search !== shownSearch) {
    setShownSearch(search);
    // Unless it's this field's own search
    if (search !== typed) {
      setText(search);
    }
  }

  // Only once the typed text changes, as the search it was can change elsewhere meanwhile
  const searchTyped = useEffectEvent(onSearch);
  useEffect(() => {
    searchTyped(typed);
  }, [typed]);

  return (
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
        placeholder={t($ => $.web.mediaBrowser.searchPlaceholder)}
        aria-label={t($ => $.web.mediaBrowser.search)}
        autoComplete="off"
      />
    </InputGroup>
  );
}

/**
 * The Sources whose files the Media Browser keeps, as a row of chips that scrolls: All sources, then
 * each Source by its folder's or app's name, with its full place on hover. The picked one scrolls
 * into view.
 */
function SourceChips({
  sourceId,
  onSourceIdChange,
}: {
  sourceId: string | null;
  onSourceIdChange: (sourceId: string | null) => void;
}) {
  const {t} = useTranslation('web');
  const sourceTypeTexts = useSourceTypeTexts();
  const mediaTypeNames = useMediaTypeNames();
  const {data: sources} = useSuspenseQuery(sourcesQuery);
  const labels = sourceLabels(sources, {
    radarr: sourceTypeTexts.radarr.name,
    sonarr: sourceTypeTexts.sonarr.name,
    sportarr: sourceTypeTexts.sportarr.name,
    chaptarr: sourceTypeTexts.chaptarr.name,
  });
  const chipClasses = cn(toggleVariants({variant: 'chip', size: 'sm'}), 'shrink-0 snap-start');

  return (
    <ScrollRow variant="chips" className="min-w-0 max-w-max flex-1 basis-0 @max-md:basis-full">
      <RadioGroup
        aria-label={t($ => $.web.mediaBrowser.source)}
        value={sourceId ?? ALL_SOURCES}
        onValueChange={value => {
          onSourceIdChange(value === ALL_SOURCES ? null : value);
        }}
        // Its chips are the row's own items, which snap as they scroll
        className="contents"
      >
        <Radio.Root value={ALL_SOURCES} className={chipClasses}>
          {t($ => $.web.mediaBrowser.allSources)}
        </Radio.Root>
        {labels.map(({source, name, place}) => (
          <Tooltip key={source.id}>
            <TooltipTrigger
              render={
                <Radio.Root
                  ref={source.id === sourceId ? scrollIntoRow : undefined}
                  value={source.id}
                  className={chipClasses}
                />
              }
            >
              <SourceTypeIcon type={source.type} className="size-4 shrink-0" />
              {name}
            </TooltipTrigger>
            <TooltipContent className="flex-col items-start gap-0.5">
              <span className="font-mono break-all">{place}</span>
              <span className="opacity-75">
                {mediaTypeNames[source.media_type]}
                {source.import_status && (
                  <>
                    {/* i18next-instrument-ignore: a separator, the same in every language */}
                    {' · '}
                    {t($ => $.web.sources.fileCount, {count: source.import_status.file_count})}
                  </>
                )}
              </span>
            </TooltipContent>
          </Tooltip>
        ))}
      </RadioGroup>
    </ScrollRow>
  );
}

/**
 * Keeps the picked chip in view in its row, centered when it can be, as a link of the Sources page
 * can pick one past the row's end: as it shows, and again as the row resizes, such as when the
 * Unmatched count shows beside it. A ref callback, which React calls as the chip becomes the picked
 * one.
 */
function scrollIntoRow(chip: HTMLElement | null): (() => void) | undefined {
  const track = chip?.closest<HTMLElement>('[data-slot="scroll-row-track"]');
  if (!(chip && track)) {
    return undefined;
  }
  const observer = new ResizeObserver(() => {
    const left =
      chip.getBoundingClientRect().left - track.getBoundingClientRect().left + track.scrollLeft;
    const centered = left - (track.clientWidth - chip.offsetWidth) / 2;
    // Within the row's scroll, as the row snaps a scroll past its end back to the start
    track.scrollLeft = Math.min(Math.max(centered, 0), track.scrollWidth - track.clientWidth);
  });
  observer.observe(track);
  return () => {
    observer.disconnect();
  };
}
