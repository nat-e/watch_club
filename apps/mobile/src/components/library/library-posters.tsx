import {Button} from '@expo/ui';
import type {ContentType, LibraryContent} from '@watchclub/api';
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
import {useWatchBadge, type WatchBadge} from '@watchclub/core/watch-progress/watch-progress';
import {SymbolView} from 'expo-symbols';
import {useTranslation} from 'react-i18next';
import {
  ActivityIndicator,
  FlatList,
  Pressable,
  Text,
  useWindowDimensions,
  View,
} from 'react-native';
import {useCSSVariable} from 'uniwind';
import {Chip} from '@/components/chip';
import {ChoiceChips} from '@/components/choice-chips';
import {openContentScreen} from '@/components/contents/content-screen';
import {Poster} from '@/components/contents/poster';
import {Message} from '@/components/message';
import {PlayOrRequestCircle} from '@/components/requests/play-or-request-button';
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
      renderItem={({item}) => <PosterTile content={item} width={posterWidth} />}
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
      contentContainerClassName="grow gap-4 pb-4"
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

/**
 * A Content's poster, `width` points wide, with its title under it, which opens its screen. Its
 * Play or Request button sits on the poster, and its badge once the User started it, as on Browse's
 * cards on the web.
 */
function PosterTile({content, width}: {content: LibraryContent; width: number}) {
  const watchBadge = useWatchBadge(content);
  return (
    <View style={{width}} className="gap-1">
      <Pressable
        accessibilityRole="button"
        accessibilityLabel={content.title}
        accessibilityValue={watchBadge ? {text: watchBadge.label} : undefined}
        onPress={() => {
          openContentScreen(content);
        }}
        className="rounded-lg active:opacity-70 focus:bg-accent"
      >
        <Poster image={content.poster} width={width} />
      </Pressable>
      {/* Over the middle of the poster, which taps beside the circle, or on one that has nothing
          to do, still open */}
      <View
        pointerEvents="box-none"
        className="absolute inset-x-0 top-0 aspect-2/3 items-center justify-center"
      >
        <PlayOrRequestCircle content={content} />
      </View>
      {watchBadge && <WatchBadgeSymbol badge={watchBadge} />}
      <Text className="text-xs text-muted-foreground" numberOfLines={1}>
        {content.title}
      </Text>
    </View>
  );
}

/**
 * A check over the poster of a Content the User watched, or a half circle on one in progress. The
 * poster reads its label, and takes its taps.
 */
function WatchBadgeSymbol({badge}: {badge: WatchBadge}) {
  const [success, primary] = useCSSVariable(['--color-success', '--color-primary']);
  return (
    <View
      pointerEvents="none"
      accessibilityElementsHidden
      importantForAccessibility="no-hide-descendants"
      className="absolute top-1.5 right-1.5 size-6 items-center justify-center rounded-full bg-black/80"
    >
      <SymbolView
        name={
          badge.isWatched
            ? {ios: 'checkmark', android: 'check'}
            : {ios: 'circle.lefthalf.filled', android: 'contrast'}
        }
        tintColor={String(badge.isWatched ? success : primary)}
        size={14}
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
