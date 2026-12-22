import type {Media} from '@watchclub/api';
import {type MediaGroup, useEpisodeDetails, useEpisodes} from '@watchclub/core/contents/media';
import {useMarkWatched} from '@watchclub/core/watch-progress/watch-progress';
import {router} from 'expo-router';
import {SymbolView} from 'expo-symbols';
import {useTranslation} from 'react-i18next';
import {ActivityIndicator, FlatList, Pressable, Text, View} from 'react-native';
import {toast} from 'sonner-native';
import {useCSSVariable} from 'uniwind';
import {ChoiceChips} from '@/components/choice-chips';
import {SizedImage} from '@/components/contents/sized-image';
import {watchedSymbol} from '@/components/contents/watched-symbol';
import {StatusScreen} from '@/components/layouts/status-screen';

/** A TV Show's Episodes, of the season the User picks, the first one at first. */
export function Episodes({contentId}: {contentId: string}) {
  const {t} = useTranslation('core');
  const {status, seasons, season, pickSeason, retry} = useEpisodes(contentId);

  if (status === 'loading') {
    return (
      <View className="flex-1 items-center justify-center">
        <ActivityIndicator accessibilityLabel={t($ => $.core.contents.loading)} />
      </View>
    );
  }
  if (status === 'failed') {
    return (
      <StatusScreen
        description={t($ => $.core.errors.somethingWentWrong)}
        actions={[{label: t($ => $.core.controls.tryAgain), onPress: retry}]}
      />
    );
  }

  const seasonName = (number: number) => t($ => $.core.episodes.season, {number});
  return (
    <FlatList
      data={season?.media ?? []}
      keyExtractor={episode => episode.id}
      renderItem={({item}) => <EpisodeRow contentId={contentId} episode={item} />}
      ListHeaderComponent={
        season && (
          <>
            {seasons.length > 1 ? (
              <ChoiceChips
                variant="pill"
                label={t($ => $.core.contents.episodes)}
                options={seasons.map(each => ({
                  value: String(each.number),
                  label: seasonName(each.number),
                }))}
                value={String(season.number)}
                onChange={number => {
                  pickSeason(Number(number));
                }}
              />
            ) : (
              <Text className="px-4 py-2 text-sm font-semibold text-foreground">
                {seasonName(season.number)}
              </Text>
            )}
            <SeasonCheck contentId={contentId} season={season} />
          </>
        )
      }
      contentContainerClassName="pb-8"
      contentInsetAdjustmentBehavior="automatic"
    />
  );
}

/** Marks the season as watched or not. Disabled while none of its Episodes is out. */
function SeasonCheck({contentId, season}: {contentId: string; season: MediaGroup}) {
  const {isWatched, label, actionLabel, toggle} = useMarkWatched(
    // biome-ignore-start lint/style/useNamingConvention: the API's fields are snake_case
    {id: contentId, content_type: 'tv_show'},
    {kind: 'group', group_number: season.number},
    // biome-ignore-end lint/style/useNamingConvention: the API's fields are snake_case
    message => {
      toast.error(message);
    },
  );
  const isDisabled = toggle === null;
  return (
    <Pressable
      accessibilityRole="button"
      accessibilityLabel={label}
      accessibilityHint={actionLabel}
      accessibilityState={{disabled: isDisabled}}
      disabled={isDisabled}
      onPress={() => {
        toggle?.();
      }}
      // Its circle sits above the Episodes' ones
      className="mx-1 flex-row items-center self-end rounded-md pl-3 active:bg-pressed focus:bg-accent"
    >
      <Text
        className={`text-sm font-semibold ${isDisabled ? 'text-disabled-foreground' : 'text-muted-foreground'}`}
      >
        {label}
      </Text>
      <WatchedCircle isWatched={isWatched} isDisabled={isDisabled} />
    </Pressable>
  );
}

/** Marks the Episode as watched or not. */
function EpisodeCheck({contentId, episode}: {contentId: string; episode: Media}) {
  const {t} = useTranslation('core');
  const {number} = useEpisodeDetails(episode);
  const {isWatched, actionLabel, toggle} = useMarkWatched(
    // biome-ignore-start lint/style/useNamingConvention: the API's fields are snake_case
    {id: contentId, content_type: 'tv_show'},
    {kind: 'media', media_id: episode.id},
    // biome-ignore-end lint/style/useNamingConvention: the API's fields are snake_case
    message => {
      toast.error(message);
    },
  );
  const isDisabled = toggle === null;
  return (
    <Pressable
      accessibilityRole="checkbox"
      accessibilityLabel={t($ => $.core.episodes.watchedEpisode, {number})}
      accessibilityHint={actionLabel}
      accessibilityState={{checked: isWatched, disabled: isDisabled}}
      disabled={isDisabled}
      onPress={() => {
        toggle?.();
      }}
      className="rounded-full active:bg-pressed focus:bg-accent"
    >
      <WatchedCircle isWatched={isWatched} isDisabled={isDisabled} />
    </Pressable>
  );
}

/** The circle of a check, as large as a finger needs, green with a check once it's watched. */
function WatchedCircle({isWatched, isDisabled}: {isWatched: boolean; isDisabled: boolean}) {
  const [mutedForeground, disabledForeground, success] = useCSSVariable([
    '--color-muted-foreground',
    '--color-disabled-foreground',
    '--color-success',
  ]);
  const enabledColor = isWatched ? success : mutedForeground;
  return (
    <View className="size-12 items-center justify-center">
      <SymbolView
        name={watchedSymbol(isWatched)}
        tintColor={String(isDisabled ? disabledForeground : enabledColor)}
        size={22}
      />
    </View>
  );
}

/**
 * A TV Show Episode: its still, its number, title, runtime and when it comes out, and the watched
 * check once it's out. An Episode in the Library plays when the row is pressed, and shows Play over
 * its still. The still is grey before it comes out. Its overview would crowd the list.
 */
function EpisodeRow({contentId, episode}: {contentId: string; episode: Media}) {
  const details = useEpisodeDetails(episode);
  const notes = [details.runtime, details.releaseNote].filter(note => note !== null);
  return (
    <View className="flex-row items-start pr-1">
      {/* One stop for a TV's remote and for screen readers, which read it whole */}
      <Pressable
        accessible
        focusable
        accessibilityRole={details.canPlay ? 'button' : undefined}
        disabled={!details.canPlay}
        onPress={() => {
          router.push({pathname: '/watch/[mediaId]', params: {mediaId: episode.id}});
        }}
        className="flex-1 flex-row items-start gap-4 py-2 pl-4 active:bg-pressed focus:bg-accent"
      >
        <View
          className={`aspect-video w-28 overflow-hidden rounded-md bg-accent ${
            details.isOut ? '' : 'opacity-60'
          }`}
        >
          {episode.image && <SizedImage image={episode.image} style={{flex: 1}} />}
          {details.canPlay && (
            <View className="absolute inset-0 items-center justify-center">
              <SymbolView
                name={{ios: 'play.circle.fill', android: 'play_circle'}}
                tintColor="white"
                size={32}
              />
            </View>
          )}
        </View>
        <View className="flex-1 gap-1">
          <Text className="text-base text-foreground">
            <Text className="font-semibold">{details.code}</Text>
            {/* i18next-instrument-ignore: a separator, the same in every language */}
            {episode.title && ` · ${episode.title}`}
          </Text>
          {notes.length > 0 && (
            <Text className="text-xs text-muted-foreground">{notes.join('  ')}</Text>
          )}
        </View>
      </Pressable>
      {/* Its place stays, so the rows' texts line up */}
      {details.isOut ? (
        <EpisodeCheck contentId={contentId} episode={episode} />
      ) : (
        <View className="size-12" />
      )}
    </View>
  );
}
