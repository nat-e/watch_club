import {useQuery} from '@tanstack/react-query';
import {type Content, type ContentType, type ExternalContentId, hasCode} from '@watchclub/api';
import {
  contentQuery,
  creditedPeople,
  initials,
  LONG_OVERVIEW_LENGTH,
  useContentDetails,
  useCreditedPeopleHeading,
  useCreditRole,
  useGenreNames,
} from '@watchclub/core/contents/content';
import {useDownloadableMediaId} from '@watchclub/core/library/downloads';
import {useMarkContentWatched} from '@watchclub/core/watch-progress/watch-progress';
import {router, Stack, useLocalSearchParams} from 'expo-router';
import {SymbolView} from 'expo-symbols';
import {type ReactNode, useState} from 'react';
import {useTranslation} from 'react-i18next';
import {ActivityIndicator, Linking, Pressable, ScrollView, Text, View} from 'react-native';
import {toast} from 'sonner-native';
import {useCSSVariable} from 'uniwind';
import {Poster} from '@/components/contents/poster';
import {SizedImage} from '@/components/contents/sized-image';
import {WatchedSymbol} from '@/components/contents/watched-symbol';
import {ConversationsSection} from '@/components/conversations/conversations-section';
import {StatusScreen} from '@/components/layouts/status-screen';
import {CAN_DOWNLOAD, DownloadButton} from '@/components/library/download-button';
import {PlaylistsSection} from '@/components/playlists/playlists-section';
import {PlayOrRequestButton} from '@/components/requests/play-or-request-button';
import {ScrollRow} from '@/components/scroll-row';
import {WatchersSection} from '@/components/watch-progress/watchers-section';

/** Opens the Content's screen, in the Browse tab, which holds the Content screens. */
export function openContentScreen({content_type, external_id}: ExternalContentId): void {
  const params = {id: external_id};
  switch (content_type) {
    case 'movie':
      router.push({pathname: '/movies/[id]', params});
      break;
    case 'tv_show':
      router.push({pathname: '/shows/[id]', params});
      break;
    case 'sports_event':
      router.push({pathname: '/sports/[id]', params});
      break;
    case 'book':
      router.push({pathname: '/books/[id]', params});
      break;
  }
}

/** The screen of the Content whose External ID is the route's `id`, with its title in the header. */
export function ContentScreen({contentType}: {contentType: ContentType}) {
  const {t} = useTranslation('core');
  const {id} = useLocalSearchParams<{id: string}>();
  // biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
  const content = useQuery(contentQuery({content_type: contentType, external_id: id}));
  const messages = useMessages(contentType);

  if (hasCode(content.error, 'not_found')) {
    return <StatusScreen description={messages.notFound} actions={[]} />;
  }
  if (content.isError) {
    return (
      <StatusScreen
        description={messages.loadFailed}
        actions={[
          {
            label: t($ => $.core.controls.tryAgain),
            onPress: () => {
              void content.refetch();
            },
          },
        ]}
      />
    );
  }
  return (
    <>
      <Stack.Screen options={{title: content.data?.title ?? ''}} />
      {content.isPending && (
        <View className="flex-1 items-center justify-center">
          <ActivityIndicator accessibilityLabel={t($ => $.core.contents.loading)} />
        </View>
      )}
      {content.data && <ContentDetails content={content.data} />}
    </>
  );
}

/**
 * A Content's header on its dimmed backdrop, then the User's Conversations about it, with
 * Recommend, its Watchers, the Playlists that hold it, with Add to playlist, and its cast or
 * authors.
 */
function ContentDetails({content}: {content: Content}) {
  const genreNames = useGenreNames();
  return (
    <ScrollView contentInsetAdjustmentBehavior="automatic" contentContainerClassName="pb-8">
      <View className="items-center gap-4 px-4 py-6">
        {content.backdrop && (
          <View
            className="absolute inset-0"
            accessibilityElementsHidden
            importantForAccessibility="no-hide-descendants"
          >
            <SizedImage image={content.backdrop} style={{flex: 1}} />
            <View className="absolute inset-0 bg-background/80" />
          </View>
        )}
        <Poster image={content.poster} width={112} />
        <View className="items-center gap-1">
          <Text
            accessibilityRole="header"
            className="text-center font-heading text-3xl text-foreground"
          >
            {content.title}
          </Text>
          <Details content={content} />
        </View>
        {content.genres.length > 0 && (
          <View className="flex-row flex-wrap justify-center gap-1">
            {content.genres.map(genre => (
              <Text
                key={genre}
                className="overflow-hidden rounded-full border border-border bg-secondary px-2 py-0.5 text-xs font-semibold text-secondary-foreground"
              >
                {genreNames[genre]}
              </Text>
            ))}
          </View>
        )}
        {content.overview && <Overview text={content.overview} />}
        <Actions content={content} />
      </View>
      <ConversationsSection content={content} />
      <WatchersSection content={content} />
      <PlaylistsSection content={content} />
      <CreditedPeople content={content} />
    </ScrollView>
  );
}

/**
 * "🇫🇷 2003 · Movie · 1 hr 44 min · ★ 6.8": the original language's flag next to the year, then the
 * rating, which opens the Content on TMDB. A Sports Event shows its day and league: "April 13,
 * 2024 · Sports event · UFC".
 */
function Details({content}: {content: Content}) {
  const {t} = useTranslation('core');
  const details = useContentDetails(content);
  const languageLabel =
    details.originalLanguage &&
    t($ => $.core.contents.originalLanguage, {language: details.originalLanguage.name});
  const firstDetail = [details.originalLanguage?.flag, details.date]
    .filter(text => Boolean(text))
    .join(' ');
  const texts = [firstDetail, details.contentType, details.detail].filter(text => Boolean(text));
  // The flag means nothing to screen readers: they read the language's name instead
  const spokenTexts = [languageLabel, details.date, details.contentType, details.detail].filter(
    text => Boolean(text),
  );
  const ratingUrl = details.ratingUrl;

  return (
    <View className="flex-row flex-wrap items-center justify-center gap-x-2">
      <Text
        accessibilityLabel={spokenTexts.join(', ')}
        className="text-center text-sm text-muted-foreground"
      >
        {texts.join(' · ')}
      </Text>
      {details.rating && (
        <Pressable
          accessibilityRole="link"
          accessibilityHint={t($ => $.core.contents.seeOnTmdb)}
          disabled={ratingUrl === null}
          onPress={() => {
            if (ratingUrl !== null) {
              void Linking.openURL(ratingUrl);
            }
          }}
          className="rounded-sm focus:bg-accent"
        >
          {/* i18next-instrument-ignore: a separator and a star, the same in every language */}
          <Text className="text-sm font-semibold text-foreground">
            <Text className="font-normal text-muted-foreground">· </Text>
            <Text className="text-warning">★</Text> {details.rating}
          </Text>
        </Pressable>
      )}
    </View>
  );
}

/** The overview: a long one shortened to a few lines, with More to read it whole. */
function Overview({text}: {text: string}) {
  const {t} = useTranslation('core');
  const [isExpanded, setIsExpanded] = useState(false);
  const isLong = text.length > LONG_OVERVIEW_LENGTH;
  return (
    <View className="items-center gap-1">
      <Text
        numberOfLines={isLong && !isExpanded ? 3 : undefined}
        className="text-center text-base text-muted-foreground"
      >
        {text}
      </Text>
      {isLong && (
        <Pressable
          accessibilityRole="button"
          accessibilityState={{expanded: isExpanded}}
          onPress={() => {
            setIsExpanded(!isExpanded);
          }}
          className="rounded-md px-3 py-1.5 active:bg-pressed focus:bg-accent"
        >
          <Text className="text-sm font-semibold text-foreground">
            {isExpanded ? t($ => $.core.contents.less) : t($ => $.core.contents.more)}
          </Text>
        </Pressable>
      )}
    </View>
  );
}

/**
 * Play or Request first, then the quieter Episodes of a TV Show, Watch trailer, Download for a Movie
 * or a Sports Event in the Library, and Mark as watched, or Mark as read for a Book.
 */
function Actions({content}: {content: Content}) {
  const {t} = useTranslation('core');
  const {isWatched, label, actionLabel, toggle} = useMarkContentWatched(content, message => {
    toast.error(message);
  });
  const downloadableMediaId = useDownloadableMediaId(content);
  const trailerUrl = content.trailer_url;
  return (
    <View className="w-full items-center gap-4">
      <PlayOrRequestButton content={content} />
      {/* Up to the screen's edges, so that three actions fit side by side on a small phone. Larger
          text wraps them */}
      <View className="-mx-4 flex-row flex-wrap justify-center gap-x-1 gap-y-4">
        {content.content_type === 'tv_show' && content.media_group_count > 0 && (
          <RoundAction
            label={t($ => $.core.contents.episodes)}
            renderSymbol={color => (
              <SymbolView
                name={{ios: 'list.bullet.rectangle', android: 'video_library'}}
                tintColor={color}
                size={22}
              />
            )}
            onPress={() => {
              router.push({
                pathname: '/episodes/[contentId]',
                params: {contentId: content.id, title: content.title},
              });
            }}
          />
        )}
        {trailerUrl && (
          <RoundAction
            label={t($ => $.core.contents.watchTrailer)}
            renderSymbol={color => (
              <SymbolView
                name={{ios: 'play.circle', android: 'play_circle'}}
                tintColor={color}
                size={22}
              />
            )}
            onPress={() => {
              void Linking.openURL(trailerUrl);
            }}
          />
        )}
        {CAN_DOWNLOAD && downloadableMediaId !== null && (
          <DownloadButton
            mediaId={downloadableMediaId}
            render={({press, isLoading}) => (
              <RoundAction
                label={t($ => $.core.downloads.download)}
                renderSymbol={color => (
                  <SymbolView
                    name={{ios: 'arrow.down.circle', android: 'download'}}
                    tintColor={color}
                    size={22}
                  />
                )}
                isBusy={isLoading}
                onPress={press}
              />
            )}
          />
        )}
        <RoundAction
          label={label}
          hint={isWatched ? actionLabel : undefined}
          renderSymbol={color => <WatchedSymbol isWatched={isWatched} color={color} />}
          disabled={toggle === null}
          onPress={() => {
            toggle?.();
          }}
        />
      </View>
    </View>
  );
}

/**
 * A quiet action beside the main one: its symbol in a circle, with its label under it. A disabled
 * one dims its symbol and label, and keeps its circle solid so that the backdrop doesn't show
 * through. Its label fits on one line, so one that changes, such as Mark as watched, moves nothing.
 */
function RoundAction({
  label,
  hint,
  renderSymbol,
  onPress,
  disabled = false,
  isBusy = false,
}: {
  label: string;
  /** The action of a press, for screen readers, when the label says a state instead */
  hint?: string;
  /** Returns its symbol, in the color the action gives it */
  renderSymbol: (color: string) => ReactNode;
  onPress?: () => void;
  disabled?: boolean;
  /** Whether its press is still at work, which a spinner shows in place of its symbol */
  isBusy?: boolean;
}) {
  const [foreground, disabledForeground] = useCSSVariable([
    '--color-foreground',
    '--color-disabled-foreground',
  ]);
  const color = String(disabled ? disabledForeground : foreground);
  return (
    <Pressable
      accessibilityRole="button"
      accessibilityLabel={label}
      accessibilityHint={hint}
      accessibilityState={{busy: isBusy, disabled}}
      disabled={disabled}
      onPress={onPress}
      className="min-w-28 items-center gap-1 rounded-md"
    >
      {/* The border shows which one a TV's remote is on */}
      <View className="size-12 items-center justify-center rounded-full border border-border bg-secondary focus:border-ring">
        {isBusy ? <ActivityIndicator color={color} /> : renderSymbol(color)}
      </View>
      <Text
        className={`text-center text-xs ${disabled ? 'text-disabled-foreground' : 'text-muted-foreground'}`}
      >
        {label}
      </Text>
    </Pressable>
  );
}

/**
 * The people credited for the Content, as round photos in a row that scrolls sideways: a Movie's or
 * a TV Show's directors then actors, or a Book's authors, illustrators and narrators.
 */
function CreditedPeople({content}: {content: Content}) {
  const heading = useCreditedPeopleHeading(content.content_type);
  const creditRole = useCreditRole();
  const people = creditedPeople(content.credits);
  if (people.length === 0) {
    return null;
  }

  return (
    <View className="gap-3 pt-4">
      <Text accessibilityRole="header" className="px-4 font-heading text-xl text-foreground">
        {heading}
      </Text>
      <ScrollRow contentContainerClassName="gap-4 px-4">
        {people.map((credit, index) => {
          const role = creditRole(credit);
          return (
            // Credits keep their order, and have no ID
            // biome-ignore lint/suspicious/noArrayIndexKey: see above
            <View key={index} className="w-24 items-center gap-2" accessible>
              <View className="size-20 items-center justify-center overflow-hidden rounded-full bg-secondary">
                {credit.photo ? (
                  <SizedImage image={credit.photo} style={{width: 80, height: 80}} />
                ) : (
                  <Text className="text-sm font-semibold text-muted-foreground">
                    {initials(credit.name)}
                  </Text>
                )}
              </View>
              <View className="w-full items-center">
                <Text
                  numberOfLines={2}
                  className="text-center text-sm font-semibold text-foreground"
                >
                  {credit.name}
                </Text>
                {role && (
                  <Text numberOfLines={1} className="text-xs text-muted-foreground">
                    {role}
                  </Text>
                )}
              </View>
            </View>
          );
        })}
      </ScrollRow>
    </View>
  );
}

/** Returns the screen's messages, whose words depend on the type of Content, such as its gender. */
function useMessages(contentType: ContentType): {notFound: string; loadFailed: string} {
  const {t} = useTranslation('core');
  switch (contentType) {
    case 'movie':
      return {
        notFound: t($ => $.core.contents.notFound, {context: 'movie'}),
        loadFailed: t($ => $.core.contents.loadFailed, {context: 'movie'}),
      };
    case 'tv_show':
      return {
        notFound: t($ => $.core.contents.notFound, {context: 'tvShow'}),
        loadFailed: t($ => $.core.contents.loadFailed, {context: 'tvShow'}),
      };
    case 'sports_event':
      return {
        notFound: t($ => $.core.contents.notFound, {context: 'sportsEvent'}),
        loadFailed: t($ => $.core.contents.loadFailed, {context: 'sportsEvent'}),
      };
    case 'book':
      return {
        notFound: t($ => $.core.contents.notFound, {context: 'book'}),
        loadFailed: t($ => $.core.contents.loadFailed, {context: 'book'}),
      };
  }
}
