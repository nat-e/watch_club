import type {Playlist, SearchResult} from '@watchclub/api';
import {DEFAULT_SEARCH_FILTERS, useSearch, useTypedQuery} from '@watchclub/core/contents/search';
import {type HoldToggle, useSearchResultToggles} from '@watchclub/core/playlists/playlists';
import {usePlaylistName} from '@watchclub/core/playlists/words';
import {CircleCheckIcon, CirclePlusIcon, SearchIcon} from 'lucide-react';
import {useState} from 'react';
import {useTranslation} from 'react-i18next';
import {toast} from 'sonner';
import {
  SearchFilterChips,
  SearchResultSummary,
  SearchStatus,
} from '@/components/contents/search-results';
import {LoadMore} from '@/components/load-more';
import {Button} from '@/components/ui/button';
import {
  Dialog,
  DialogClose,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from '@/components/ui/dialog';
import {InputGroup, InputGroupAddon, InputGroupInput} from '@/components/ui/input-group';

/**
 * The dialog that adds Content from inside a Playlist, as in the Phoenix app: the User searches as
 * on the search page, and picking a result adds it, or takes it out once the Playlist holds it.
 * Over the whole screen on phones.
 */
export function AddContentDialog({
  playlist,
  open,
  onOpenChange,
}: {
  playlist: Playlist;
  open: boolean;
  onOpenChange: (open: boolean) => void;
}) {
  const {t} = useTranslation('core');
  const playlistName = usePlaylistName();
  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      {/* Over the whole screen on phones, where `!` beats the dialog's own width */}
      <DialogContent className="flex h-[min(44rem,calc(100dvh-4rem))] flex-col gap-4 md:max-w-xl max-md:h-dvh max-md:max-h-dvh max-md:max-w-none! max-md:rounded-none max-md:border-0">
        <DialogHeader className="pr-8">
          <DialogTitle className="text-lg">
            {t($ => $.core.playlists.addTo, {playlist: playlistName(playlist)})}
          </DialogTitle>
        </DialogHeader>
        {/* In the dialog's content, so that each opening starts with a new search */}
        <ContentSearch playlistId={playlist.id} />
        <DialogFooter>
          <DialogClose render={<Button />}>{t($ => $.core.playlists.done)}</DialogClose>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

/** The search, with its filters, whose results each add or remove their Content. */
function ContentSearch({playlistId}: {playlistId: string}) {
  const {t} = useTranslation('core');
  const [text, setText] = useState('');
  const [filters, setFilters] = useState(DEFAULT_SEARCH_FILTERS);
  const query = useTypedQuery(text);
  const search = useSearch(query, filters);
  const toggles = useSearchResultToggles(playlistId, search.results, message => {
    toast.error(message);
  });

  return (
    <>
      <div className="flex flex-col gap-3">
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
            placeholder={t($ => $.core.search.search)}
            aria-label={t($ => $.core.search.search)}
            autoComplete="off"
            autoFocus
          />
        </InputGroup>
        <div className="flex">
          <SearchFilterChips filters={filters} onFiltersChange={setFilters} />
        </div>
      </div>
      <div className="-mx-2 min-h-0 flex-1 overflow-y-auto px-2">
        <SearchStatus
          status={search.status}
          query={query.trim()}
          count={search.results.length}
          retry={search.retry}
          hint={t($ => $.core.playlists.searchHint)}
        />
        {search.results.length > 0 && (
          <ul aria-label={t($ => $.core.search.results)} className="flex flex-col gap-px">
            {search.results.map(result => (
              <li key={`${result.content_type}/${result.external_id}`}>
                <ResultToggle
                  result={result}
                  toggle={toggles.toggleOf(result)}
                  onToggle={() => {
                    toggles.toggle(result);
                  }}
                />
              </li>
            ))}
          </ul>
        )}
        {/* Anew for each search, whose first pages load as the previous one's did */}
        {search.hasMore && (
          <LoadMore
            key={`${filters.scope}/${filters.inLibrary}/${query}`}
            loadMore={search.loadMore}
            loadedPages={search.loadedPages}
          />
        )}
      </div>
    </>
  );
}

/**
 * A search result, as a button pressed while the Playlist holds its Content, which adds it or
 * takes it out. Adding fetches a Content nobody opened yet from its Metadata Provider first, which
 * takes a moment.
 */
function ResultToggle({
  result,
  toggle,
  onToggle,
}: {
  result: SearchResult;
  toggle: HoldToggle;
  onToggle: () => void;
}) {
  return (
    <button
      type="button"
      aria-pressed={toggle.isOn}
      // Rather than disabled, which would take the focus away
      aria-disabled={toggle.isDisabled}
      onClick={onToggle}
      className="flex w-full items-center gap-4 rounded-md p-2 text-start transition-colors outline-none hover:bg-accent focus-visible:ring-2 focus-visible:ring-focus-ring aria-disabled:cursor-progress aria-pressed:bg-selected"
    >
      <SearchResultSummary result={result} />
      {toggle.isOn ? (
        <CircleCheckIcon className="size-icon shrink-0 text-success" />
      ) : (
        <CirclePlusIcon className="size-icon shrink-0 text-muted-foreground" />
      )}
    </button>
  );
}
