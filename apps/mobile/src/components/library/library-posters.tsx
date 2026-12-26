import {Button} from '@expo/ui';
import type {ContentType} from '@watchclub/api';
import {hideRevealedPoster} from '@watchclub/core/contents/poster-reveal';
import {
  type BrowseQuery,
  changeContentType,
  clearFilters,
  isFiltered,
  LIBRARY_CONTENT_TYPES,
  type Library,
  useEmptyLibraryText,
  useLibraryContentTypeNames,
  useNotWatchedLabel,
} from '@watchclub/core/library/browse';
import {useTranslation} from 'react-i18next';
import {ActivityIndicator, FlatList, useWindowDimensions, View} from 'react-native';
import {Chip} from '@/components/chip';
import {ChoiceChips} from '@/components/choice-chips';
import {LibraryPoster} from '@/components/library/library-poster';
import {Message} from '@/components/message';
import {useAnnouncement} from '@/components/text';

/** The space around and between the posters, in points */
const GAP = 12;

/** The narrowest a poster shows, in points, past three a row */
const MIN_POSTER_WIDTH = 120;

/**
 * Browse's Content Types, Not watched and Recommended by friends, then the Library's Content of the
 * Content Type picked as posters, three a row on phones, which load more as the User scrolls. Or
 * what shows in their place: a spinner, an error, nothing that matches the filters, which it offers
 * to clear, or a Content Type the Library has none of. Each poster opens its Content's screen.
 */
export function LibraryPosters({
  library,
  query,
  onQueryChange,
}: {
  library: Library;
  query: BrowseQuery;
  onQueryChange: (query: BrowseQuery) => void;
}) {
  const {width} = useWindowDimensions();
  const columns = Math.max(3, Math.floor((width - GAP) / (MIN_POSTER_WIDTH + GAP)));
  const posterWidth = (width - GAP * (columns + 1)) / columns;

  return (
    <FlatList
      // Anew when the number of columns changes, which a FlatList can't do in place
      key={columns}
      data={library.contents}
      numColumns={columns}
      keyExtractor={content => content.id}
      renderItem={({item}) => <LibraryPoster content={item} width={posterWidth} />}
      onScroll={hideRevealedPoster}
      onEndReached={library.loadMore}
      // A screen ahead, so the next page is there before the User reaches the end
      onEndReachedThreshold={1}
      ListHeaderComponent={
        <View>
          <ContentTypes
            contentType={query.contentType}
            onContentTypeChange={contentType => {
              onQueryChange(changeContentType(query, contentType));
            }}
          />
          <QuickFilters query={query} onQueryChange={onQueryChange} />
        </View>
      }
      ListEmptyComponent={
        <LibraryStatus library={library} query={query} onQueryChange={onQueryChange} />
      }
      columnWrapperStyle={{gap: GAP, paddingHorizontal: GAP}}
      contentContainerClassName="grow gap-3 pb-4"
      // Under the translucent header of iOS
      contentInsetAdjustmentBehavior="automatic"
    />
  );
}

/** The pills that pick the Content Type Browse shows. */
function ContentTypes({
  contentType,
  onContentTypeChange,
}: {
  contentType: ContentType;
  onContentTypeChange: (contentType: ContentType) => void;
}) {
  const {t} = useTranslation('core');
  const contentTypeNames = useLibraryContentTypeNames();
  return (
    <ChoiceChips
      label={t($ => $.core.browse.contentType)}
      options={LIBRARY_CONTENT_TYPES.map(option => ({
        value: option,
        label: contentTypeNames[option],
      }))}
      value={contentType}
      onChange={onContentTypeChange}
    />
  );
}

/**
 * The chips that hide what the User watched, and keep what other Users recommended to them. They
 * have their own row, as a phone's screen has no room for them after the Content Types, where Users
 * would have to scroll to find them. It wraps when they don't fit, such as with large text.
 */
function QuickFilters({
  query,
  onQueryChange,
}: {
  query: BrowseQuery;
  onQueryChange: (query: BrowseQuery) => void;
}) {
  const {t} = useTranslation('core');
  const notWatchedLabel = useNotWatchedLabel(query.contentType);
  return (
    <View className="flex-row flex-wrap gap-2 px-4">
      <Chip
        role="checkbox"
        label={notWatchedLabel}
        isOn={query.notWatched}
        onPress={() => {
          onQueryChange({...query, notWatched: !query.notWatched});
        }}
      />
      <Chip
        role="checkbox"
        label={t($ => $.core.browse.recommended)}
        isOn={query.recommended}
        onPress={() => {
          onQueryChange({...query, recommended: !query.recommended});
        }}
      />
    </View>
  );
}

/** The spinner, error or empty Library that shows in place of the posters. */
function LibraryStatus({
  library,
  query,
  onQueryChange,
}: {
  library: Library;
  query: BrowseQuery;
  onQueryChange: (query: BrowseQuery) => void;
}) {
  const {t} = useTranslation('core');
  const empty = useEmptyLibraryText(query.contentType);
  const failed = t($ => $.core.browse.loadFailed);
  useAnnouncement(library.status === 'failed' ? failed : undefined);

  switch (library.status) {
    case 'loading':
      return (
        <View className="grow items-center justify-center p-6">
          <ActivityIndicator accessibilityLabel={t($ => $.core.contents.loading)} />
        </View>
      );
    case 'failed':
      return (
        <Message text={failed}>
          <Button
            variant="outlined"
            label={t($ => $.core.controls.tryAgain)}
            onPress={library.retry}
          />
        </Message>
      );
    case 'done':
      break;
  }
  if (!isFiltered(query)) {
    return <Message title={empty.title} text={empty.description} />;
  }
  return (
    <Message title={t($ => $.core.browse.noMatch)} text={t($ => $.core.browse.noMatchDescription)}>
      <Button
        variant="outlined"
        label={t($ => $.core.browse.clearFilters)}
        onPress={() => {
          onQueryChange(clearFilters(query));
        }}
      />
    </Message>
  );
}
