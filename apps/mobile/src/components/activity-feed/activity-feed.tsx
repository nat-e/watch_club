import {Button} from '@expo/ui';
import type {ActivityFeed, FeedEntryRow} from '@watchclub/core/activity-feed/activity-feed';
import {Trans, useTranslation} from 'react-i18next';
import {Pressable, Text, View} from 'react-native';
import {UserAvatar} from '@/components/accounts/user-avatar';
import {openContentScreen} from '@/components/contents/content-screen';
import {Poster} from '@/components/contents/poster';
import {Host} from '@/components/host';
import {Message} from '@/components/message';
import {useAnnouncement} from '@/components/text';

/** The width of an entry's posters, in points: they all fit on the narrowest phones */
const POSTER_WIDTH = 48;

/**
 * The Activity Feed on Home, as on the web app: a line for each thing the Users did, the latest
 * first, then Show more. It doesn't load more as the User scrolls, so that they can reach the end of
 * Home. Nothing while the feed has nothing to show.
 */
export function ActivityFeedSection({feed}: {feed: ActivityFeed}) {
  const {t} = useTranslation('core');
  if (!feed.isVisible) {
    return null;
  }

  return (
    <View className="gap-4">
      <Text accessibilityRole="header" className="px-4 font-heading text-xl text-foreground">
        {t($ => $.core.home.activity)}
      </Text>
      {feed.status === 'failed' && (
        <Message text={t($ => $.core.errors.somethingWentWrong)}>
          <Button
            variant="outlined"
            label={t($ => $.core.controls.tryAgain)}
            onPress={feed.retry}
          />
        </Message>
      )}
      {feed.entries.map(entry => (
        <FeedEntry key={entry.id} entry={entry} />
      ))}
      {feed.hasMore && <ShowMore feed={feed} />}
    </View>
  );
}

/** An entry: who finished what, when, and the posters, which open the Contents. */
function FeedEntry({entry}: {entry: FeedEntryRow}) {
  return (
    <View className="flex-row gap-2 px-4">
      <UserAvatar user={entry.user} size="sm" />
      <View className="flex-1 gap-2">
        <View>
          <Text className="text-sm text-muted-foreground">
            <FeedSentence entry={entry} />
          </Text>
          <Text className="text-xs text-subtle-foreground">{entry.time}</Text>
        </View>
        <View className="flex-row gap-2">
          {entry.contents.map(content => (
            <Pressable
              key={content.id}
              accessibilityRole="button"
              accessibilityLabel={content.title}
              onPress={() => {
                openContentScreen(content);
              }}
              className="rounded-lg active:opacity-70 focus:opacity-70"
            >
              <Poster image={content.poster} width={POSTER_WIDTH} />
            </Pressable>
          ))}
          {entry.moreCount > 0 && (
            // The sentence says it too
            <View
              accessibilityElementsHidden
              importantForAccessibility="no-hide-descendants"
              className="aspect-2/3 items-center justify-center rounded-lg bg-card"
              style={{width: POSTER_WIDTH}}
            >
              <Text className="text-sm font-semibold text-muted-foreground">
                +{entry.moreCount}
              </Text>
            </View>
          )}
        </View>
      </View>
    </View>
  );
}

/**
 * The sentence of an entry, inside a `Text`: "remy watched Example Movie and Night Shift S01E02", or
 * "You watched …" for the User's own.
 */
function FeedSentence({entry}: {entry: FeedEntryRow}) {
  const {t} = useTranslation('core');
  const emphasis = <Text className="font-semibold text-foreground" />;
  return entry.isYours ? (
    <Trans
      t={t}
      i18nKey={$ => $.core.home.youWatched}
      values={{contents: entry.contentList}}
      components={{contents: emphasis}}
    />
  ) : (
    <Trans
      t={t}
      i18nKey={$ => $.core.home.userWatched}
      values={{name: entry.user.username, contents: entry.contentList}}
      components={{name: emphasis, contents: emphasis}}
    />
  );
}

/** The button that loads the next page, or tries again after it failed. */
function ShowMore({feed}: {feed: ActivityFeed}) {
  const {t} = useTranslation('core');
  const failed = t($ => $.core.errors.somethingWentWrong);
  useAnnouncement(feed.loadMoreFailed ? failed : undefined);
  return (
    <View className="items-start gap-2 px-4">
      {feed.loadMoreFailed && <Text className="text-sm text-destructive">{failed}</Text>}
      <Host matchContents>
        <Button
          variant="outlined"
          label={
            feed.loadMoreFailed ? t($ => $.core.controls.tryAgain) : t($ => $.core.home.showMore)
          }
          disabled={feed.isLoadingMore}
          onPress={feed.loadMore}
        />
      </Host>
    </View>
  );
}
