import {FieldGroup} from '@expo/ui';
import {useQuery} from '@tanstack/react-query';
import type {LibrarySort} from '@watchclub/api';
import {useGenreNames} from '@watchclub/core/contents/content';
import {languageLabel} from '@watchclub/core/l10n';
import {
  clearFilters,
  filterChoicesQuery,
  hasRatings,
  isFiltered,
  LIBRARY_SORTS,
  MIN_RATINGS,
  type MinRating,
  useLibrarySortNames,
} from '@watchclub/core/library/browse';
import {useTranslation} from 'react-i18next';
import {SheetScreen} from '@/components/layouts/sheet-screen';
import {useBrowseQuery} from '@/components/library/browse-query';
import {checkRows} from '@/components/lists/check-rows';
import {choiceRows} from '@/components/lists/choice-rows';
import {Feedback} from '@/components/text';

/**
 * Browse's sort and filters, which open over it: the order, then the genres, decades and original
 * languages the Library's Content of its Content Type has, which load when it opens, and the rating
 * of Movies and TV Shows. Each choice applies at once. The sections stay direct children of the
 * screen, as its group only draws those as sections.
 */
export default function BrowseFilters() {
  const {t, i18n} = useTranslation('core');
  const {query, setQuery} = useBrowseQuery();
  const sortNames = useLibrarySortNames();
  const genreNames = useGenreNames();
  const {data: choices, isError} = useQuery(filterChoicesQuery(query.contentType));
  const ratingOptions = [
    {value: null, label: t($ => $.core.browse.anyRating)},
    ...MIN_RATINGS.map(rating => ({
      value: rating,
      label: t($ => $.core.browse.minRating, {rating}),
    })),
  ];

  return (
    <SheetScreen
      action={{
        label: t($ => $.core.browse.clearFilters),
        disabled: !isFiltered(query),
        onPress: () => {
          setQuery(clearFilters(query));
        },
      }}
    >
      <FieldGroup.Section title={t($ => $.core.browse.sort)}>
        {choiceRows<LibrarySort>({
          label: t($ => $.core.browse.sort),
          options: LIBRARY_SORTS.map(sort => ({value: sort, label: sortNames[sort]})),
          value: query.sort,
          onChange: async sort => {
            setQuery({...query, sort});
          },
        })}
      </FieldGroup.Section>
      {choices !== undefined && choices.genres.length > 0 && (
        <FieldGroup.Section title={t($ => $.core.browse.genre)}>
          {checkRows({
            options: choices.genres.map(genre => ({value: genre, label: genreNames[genre]})),
            value: query.genres,
            onChange: genres => {
              setQuery({...query, genres});
            },
          })}
        </FieldGroup.Section>
      )}
      {choices !== undefined && choices.decades.length > 0 && (
        <FieldGroup.Section title={t($ => $.core.browse.year)}>
          {checkRows({
            options: choices.decades.map(decade => ({
              value: decade,
              label: t($ => $.core.browse.decade, {decade}),
            })),
            value: query.decades,
            onChange: decades => {
              setQuery({...query, decades});
            },
          })}
        </FieldGroup.Section>
      )}
      {hasRatings(query.contentType) && (
        <FieldGroup.Section title={t($ => $.core.browse.rating)}>
          {choiceRows<MinRating | null>({
            label: t($ => $.core.browse.rating),
            options: ratingOptions,
            value: query.minRating,
            onChange: async minRating => {
              setQuery({...query, minRating});
            },
          })}
        </FieldGroup.Section>
      )}
      {choices !== undefined && choices.original_languages.length > 0 && (
        <FieldGroup.Section title={t($ => $.core.browse.originalLanguage)}>
          {checkRows({
            options: choices.original_languages.map(code => {
              const language = languageLabel(code, i18n.language);
              return {
                value: code,
                label: language ? `${language.flag} ${language.name}` : code.toUpperCase(),
              };
            }),
            value: query.originalLanguages,
            onChange: originalLanguages => {
              setQuery({...query, originalLanguages});
            },
          })}
        </FieldGroup.Section>
      )}
      {isError && (
        <FieldGroup.Section>
          <FieldGroup.SectionFooter>
            <Feedback error={t($ => $.core.errors.somethingWentWrong)} />
          </FieldGroup.SectionFooter>
        </FieldGroup.Section>
      )}
    </SheetScreen>
  );
}
