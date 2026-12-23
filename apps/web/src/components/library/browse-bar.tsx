import {Radio} from '@base-ui/react/radio';
import {RadioGroup} from '@base-ui/react/radio-group';
import {useQuery} from '@tanstack/react-query';
import type {FilterChoices, LibrarySort} from '@watchclub/api';
import {useGenreNames} from '@watchclub/core/contents/content';
import {languageLabel} from '@watchclub/core/l10n';
import {
  type BrowseQuery,
  changeContentType,
  countMoreFilters,
  filterChoicesQuery,
  hasMoreFilters,
  hasRatings,
  isFiltered,
  LIBRARY_CONTENT_TYPES,
  LIBRARY_SORTS,
  MIN_RATINGS,
  type MinRating,
  toggleChoice,
  useLibraryContentTypeNames,
  useLibrarySortNames,
  useNotWatchedLabel,
} from '@watchclub/core/library/browse';
import {cn} from 'cn';
import {
  ArrowDownUpIcon,
  EyeOffIcon,
  SlidersHorizontalIcon,
  StarIcon,
  UserRoundCheckIcon,
  XIcon,
} from 'lucide-react';
import {type ReactNode, type RefObject, useState} from 'react';
import {useTranslation} from 'react-i18next';
import {CONTENT_TYPE_ICONS} from '@/components/contents/content-type-icons';
import {ScrollRow} from '@/components/scroll-row';
import {Badge} from '@/components/ui/badge';
import {Button} from '@/components/ui/button';
import {Dialog, DialogContent, DialogHeader, DialogTitle} from '@/components/ui/dialog';
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuRadioGroup,
  DropdownMenuRadioItem,
  DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu';
import {Toggle, toggleVariants} from '@/components/ui/toggle';

/**
 * Browse's row of filters, as in the Phoenix app: the Content Types, Not watched, Recommended by
 * friends, the × that clears the filters while one is on, and More, which opens the other filters,
 * unless the Content Type has none, such as Books without any in the Library. The sort menu ends it.
 */
export function BrowseBar({
  query,
  onQueryChange,
  onClearFilters,
  focusAfterClearing,
}: {
  query: BrowseQuery;
  onQueryChange: (query: BrowseQuery) => void;
  onClearFilters: () => void;
  /** The button to focus after the filters clear, as the one that clears them is gone */
  focusAfterClearing: RefObject<HTMLButtonElement | null>;
}) {
  const {t} = useTranslation('core');
  const contentTypeNames = useLibraryContentTypeNames();
  const [isMoreOpen, setIsMoreOpen] = useState(false);
  const notWatchedLabel = useNotWatchedLabel(query.contentType);
  const moreFilterCount = countMoreFilters(query);
  const choices = useQuery(filterChoicesQuery(query.contentType));
  // Until its choices load, or when they fail, which its dialog says
  const hasMore = choices.data === undefined || hasMoreFilters(query.contentType, choices.data);

  return (
    <div className="flex min-w-0 items-start gap-2">
      {/* The Content Types scroll, and the filters follow them, or go under them when narrow */}
      <div className="@container min-w-0 flex-1">
        <div className="flex flex-wrap items-center gap-2">
          <ScrollRow
            variant="chips"
            className="min-w-0 max-w-max flex-1 basis-0 @max-4xl:max-w-none @max-4xl:basis-full"
          >
            <RadioGroup
              aria-label={t($ => $.core.browse.contentType)}
              value={query.contentType}
              onValueChange={contentType => {
                onQueryChange(changeContentType(query, contentType));
              }}
              // Its chips are the row's own items, which snap as they scroll
              className="contents"
            >
              {LIBRARY_CONTENT_TYPES.map(contentType => {
                const Icon = CONTENT_TYPE_ICONS[contentType];
                return (
                  // `cn` lets the chip's classes replace the toggle's defaults, as `Toggle` does
                  <Radio.Root
                    key={contentType}
                    value={contentType}
                    className={cn(
                      toggleVariants({variant: 'chip', size: 'sm'}),
                      'shrink-0 snap-start',
                    )}
                  >
                    <Icon />
                    {contentTypeNames[contentType]}
                  </Radio.Root>
                );
              })}
            </RadioGroup>
          </ScrollRow>
          {/* The dividers hide once the filters wrap, as they could start or end a line */}
          <Divider className="@max-4xl:hidden" />
          <Toggle
            ref={focusAfterClearing}
            variant="chip"
            size="sm"
            pressed={query.notWatched}
            onPressedChange={notWatched => {
              onQueryChange({...query, notWatched});
            }}
          >
            <EyeOffIcon />
            {notWatchedLabel}
          </Toggle>
          <Toggle
            variant="chip"
            size="sm"
            pressed={query.recommended}
            onPressedChange={recommended => {
              onQueryChange({...query, recommended});
            }}
          >
            <UserRoundCheckIcon />
            {t($ => $.core.browse.recommended)}
          </Toggle>
          {isFiltered(query) && (
            <Button
              variant="secondary"
              size="icon-sm"
              aria-label={t($ => $.core.browse.clearFilters)}
              onClick={onClearFilters}
              className="rounded-full"
            >
              <XIcon />
            </Button>
          )}
          {hasMore && (
            <>
              <Divider className="@max-4xl:hidden" />
              <Button
                variant="secondary"
                size="sm"
                aria-haspopup="dialog"
                aria-label={
                  moreFilterCount > 0
                    ? t($ => $.core.browse.moreFiltersOn, {count: moreFilterCount})
                    : t($ => $.core.browse.moreFilters)
                }
                onClick={() => {
                  setIsMoreOpen(true);
                }}
                className="rounded-full"
              >
                <SlidersHorizontalIcon />
                {t($ => $.core.browse.more)}
                {moreFilterCount > 0 && <Badge size="sm">{moreFilterCount}</Badge>}
              </Button>
            </>
          )}
        </div>
      </div>
      <SortMenu
        sort={query.sort}
        onSortChange={sort => {
          onQueryChange({...query, sort});
        }}
      />
      <MoreFilters
        query={query}
        choices={choices.data}
        hasFailed={choices.isError}
        onQueryChange={onQueryChange}
        open={isMoreOpen}
        onOpenChange={setIsMoreOpen}
      />
    </div>
  );
}

/** A line between groups of chips. */
function Divider({className}: {className?: string}) {
  return <span aria-hidden="true" className={cn('h-6 w-px bg-border', className)} />;
}

/** The menu of the orders Browse shows the Library in: its button shows its icon only on phones. */
function SortMenu({
  sort,
  onSortChange,
}: {
  sort: LibrarySort;
  onSortChange: (sort: LibrarySort) => void;
}) {
  const {t} = useTranslation('core');
  const sortNames = useLibrarySortNames();
  return (
    <DropdownMenu>
      <DropdownMenuTrigger
        render={
          <Button
            variant="secondary"
            size="sm"
            aria-label={t($ => $.core.browse.sortedBy, {sort: sortNames[sort]})}
            className="shrink-0 rounded-full max-md:px-2"
          />
        }
      >
        <ArrowDownUpIcon />
        <span className="max-md:sr-only">{sortNames[sort]}</span>
      </DropdownMenuTrigger>
      <DropdownMenuContent align="end" className="w-auto">
        <DropdownMenuRadioGroup
          value={sort}
          onValueChange={value => {
            onSortChange(value);
          }}
        >
          {LIBRARY_SORTS.map(option => (
            <DropdownMenuRadioItem key={option} value={option}>
              {sortNames[option]}
            </DropdownMenuRadioItem>
          ))}
        </DropdownMenuRadioGroup>
      </DropdownMenuContent>
    </DropdownMenu>
  );
}

/**
 * The dialog of the filters besides the Content Type: the genres, decades and original languages
 * the Library's Content of that type has, and the rating of Movies and TV Shows. Each choice applies
 * at once.
 */
function MoreFilters({
  query,
  choices,
  hasFailed,
  onQueryChange,
  open,
  onOpenChange,
}: {
  query: BrowseQuery;
  /** The choices of the filters, once they load */
  choices?: FilterChoices;
  /** Whether the choices failed to load, which it says */
  hasFailed: boolean;
  onQueryChange: (query: BrowseQuery) => void;
  open: boolean;
  onOpenChange: (open: boolean) => void;
}) {
  const {t} = useTranslation('core');
  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent className="max-h-[calc(100dvh-4rem)] overflow-y-auto">
        <DialogHeader>
          <DialogTitle className="text-lg">{t($ => $.core.browse.filters)}</DialogTitle>
        </DialogHeader>
        {choices && (
          <FilterChoiceGroups query={query} choices={choices} onQueryChange={onQueryChange} />
        )}
        {hasFailed && (
          <p className="text-sm text-muted-foreground">
            {t($ => $.core.errors.somethingWentWrong)}
          </p>
        )}
      </DialogContent>
    </Dialog>
  );
}

/** Each kind of filter, with its choices, but the kinds without any. */
function FilterChoiceGroups({
  query,
  choices,
  onQueryChange,
}: {
  query: BrowseQuery;
  choices: FilterChoices;
  onQueryChange: (query: BrowseQuery) => void;
}) {
  const {t, i18n} = useTranslation('core');
  const genreNames = useGenreNames();
  return (
    <>
      {choices.genres.length > 0 && (
        <ChoiceGroup label={t($ => $.core.browse.genre)}>
          {choices.genres.map(genre => (
            <ChoiceChip
              key={genre}
              pressed={query.genres.includes(genre)}
              onPressedChange={() => {
                onQueryChange({...query, genres: toggleChoice(query.genres, genre)});
              }}
            >
              {genreNames[genre]}
            </ChoiceChip>
          ))}
        </ChoiceGroup>
      )}
      {choices.decades.length > 0 && (
        <ChoiceGroup label={t($ => $.core.browse.year)}>
          {choices.decades.map(decade => (
            <ChoiceChip
              key={decade}
              pressed={query.decades.includes(decade)}
              onPressedChange={() => {
                onQueryChange({...query, decades: toggleChoice(query.decades, decade)});
              }}
              className="tabular-nums"
            >
              {t($ => $.core.browse.decade, {decade})}
            </ChoiceChip>
          ))}
        </ChoiceGroup>
      )}
      {hasRatings(query.contentType) && (
        <RatingChoices
          minRating={query.minRating}
          onMinRatingChange={minRating => {
            onQueryChange({...query, minRating});
          }}
        />
      )}
      {choices.original_languages.length > 0 && (
        <ChoiceGroup label={t($ => $.core.browse.originalLanguage)}>
          {choices.original_languages.map(code => {
            const language = languageLabel(code, i18n.language);
            return (
              <ChoiceChip
                key={code}
                pressed={query.originalLanguages.includes(code)}
                onPressedChange={() => {
                  onQueryChange({
                    ...query,
                    originalLanguages: toggleChoice(query.originalLanguages, code),
                  });
                }}
              >
                {language && (
                  <span aria-hidden="true" className="text-base leading-none">
                    {language.flag}
                  </span>
                )}
                {language?.name ?? code.toUpperCase()}
              </ChoiceChip>
            );
          })}
        </ChoiceGroup>
      )}
    </>
  );
}

/** A kind of filter, such as Genre, with its chips. */
function ChoiceGroup({label, children}: {label: string; children: ReactNode}) {
  return (
    <fieldset className="flex min-w-0 flex-col gap-2">
      <legend className="mb-2 text-sm font-semibold">{label}</legend>
      <div className="flex flex-wrap gap-2">{children}</div>
    </fieldset>
  );
}

/** A choice of a filter, which turns on or off. */
function ChoiceChip({
  pressed,
  onPressedChange,
  className,
  children,
}: {
  pressed: boolean;
  onPressedChange: () => void;
  className?: string;
  children: ReactNode;
}) {
  return (
    <Toggle
      variant="chip"
      size="sm"
      pressed={pressed}
      onPressedChange={onPressedChange}
      className={className}
    >
      {children}
    </Toggle>
  );
}

/** The ratings to keep the Content rated at least, or Any. */
function RatingChoices({
  minRating,
  onMinRatingChange,
}: {
  minRating: MinRating | null;
  onMinRatingChange: (minRating: MinRating | null) => void;
}) {
  const {t} = useTranslation('core');
  const chipClasses = cn(toggleVariants({variant: 'chip', size: 'sm'}));
  return (
    <fieldset className="flex min-w-0 flex-col gap-2">
      <legend className="mb-2 text-sm font-semibold">{t($ => $.core.browse.rating)}</legend>
      <RadioGroup
        value={minRating ?? 'any'}
        onValueChange={value => {
          onMinRatingChange(MIN_RATINGS.find(rating => rating === value) ?? null);
        }}
        className="flex flex-wrap gap-2"
      >
        <Radio.Root value="any" className={chipClasses}>
          {t($ => $.core.browse.anyRating)}
        </Radio.Root>
        {MIN_RATINGS.map(rating => (
          <Radio.Root key={rating} value={rating} className={chipClasses}>
            <StarIcon className="fill-current text-warning" />
            {t($ => $.core.browse.minRating, {rating})}
          </Radio.Root>
        ))}
      </RadioGroup>
    </fieldset>
  );
}
