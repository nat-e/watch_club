import {useSuspenseQuery} from '@tanstack/react-query';
import {useTypedQuery} from '@watchclub/core/contents/search';
import {
  changeFilters,
  type MediaBrowserQuery,
  type MediaFileFilters,
} from '@watchclub/core/library/media-files';
import {isServarrSource, sourcesQuery} from '@watchclub/core/sources/sources';
import {FileQuestionIcon, SearchIcon} from 'lucide-react';
import {useEffect, useState} from 'react';
import {useTranslation} from 'react-i18next';
import {useMediaTypeNames} from '@/components/sources/texts';
import {InputGroup, InputGroupAddon, InputGroupInput} from '@/components/ui/input-group';
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from '@/components/ui/select';
import {Toggle} from '@/components/ui/toggle';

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
      <div className="flex flex-wrap items-center gap-2">
        <SourceFilter
          sourceId={query.sourceId}
          onSourceIdChange={sourceId => {
            filter({sourceId});
          }}
        />
        <Toggle
          variant="chip"
          size="sm"
          pressed={query.unmatched}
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
  );
}

/**
 * The search of the files' paths, which searches once the Instance Administrator pauses typing,
 * and shows the search again when it changes elsewhere, such as on Back.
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
  // biome-ignore lint/correctness/useExhaustiveDependencies: onSearch changes with each search
  useEffect(() => {
    onSearch(typed);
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

/** The menu of the Sources whose files the Media Browser keeps, each named by its folder or app. */
function SourceFilter({
  sourceId,
  onSourceIdChange,
}: {
  sourceId: string | null;
  onSourceIdChange: (sourceId: string | null) => void;
}) {
  const {t} = useTranslation('web');
  const mediaTypeNames = useMediaTypeNames();
  const {data: sources} = useSuspenseQuery(sourcesQuery);
  const sourceItems = sources.map(source => ({
    value: source.id,
    label: isServarrSource(source) ? source.url : source.path,
    mediaType: mediaTypeNames[source.media_type],
  }));
  const allSources = {value: ALL_SOURCES, label: t($ => $.web.mediaBrowser.allSources)};

  return (
    <Select
      items={[allSources, ...sourceItems]}
      value={sourceId ?? ALL_SOURCES}
      onValueChange={value => {
        onSourceIdChange(value === ALL_SOURCES ? null : value);
      }}
    >
      <SelectTrigger size="sm" aria-label={t($ => $.web.mediaBrowser.source)} className="max-w-80">
        <SelectValue className="truncate" />
      </SelectTrigger>
      <SelectContent alignItemWithTrigger={false} className="w-auto">
        <SelectItem value={allSources.value}>{allSources.label}</SelectItem>
        {sourceItems.map(item => (
          <SelectItem key={item.value} value={item.value}>
            <span className="font-mono">{item.label}</span>
            <span className="text-muted-foreground">{item.mediaType}</span>
          </SelectItem>
        ))}
      </SelectContent>
    </Select>
  );
}
