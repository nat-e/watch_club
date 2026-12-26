import type {Media} from '@watchclub/api';
import {type MediaGroup, useEpisodeDetails, useEpisodes} from '@watchclub/core/contents/media';
import {
  useEpisodeWatchedPercent,
  useMarkEpisodeWatched,
  useMarkSeasonWatched,
} from '@watchclub/core/watch-progress/watch-progress';
import {SymbolView} from 'expo-symbols';
import {useTranslation} from 'react-i18next';
import {ActivityIndicator, FlatList, Pressable, Text, View} from 'react-native';
import {toast} from 'sonner-native';
import {useCSSVariable} from 'uniwind';
import {ChoiceChips} from '@/components/choice-chips';
import {SizedImage} from '@/components/contents/sized-image';
import {WatchedPercentBar} from '@/components/contents/watched-percent-bar';
import {WatchedSymbol} from '@/components/contents/watched-symbol';
import {StatusScreen} from '@/components/layouts/status-screen';
import {CAN_DOWNLOAD, DownloadButton} from '@/components/library/download-button';
import {PlayButton} from '@/components/playback/play-button';

/** A TV Show's Episodes, of the season the User picks, the first one at first. */
export function Episodes({tvShowId}: {tvShowId: string}) {
  const {t} = useTranslation('core');
  const {status, seasons, season, pickSeason, retry} = useEpisodes(tvShowId);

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
      renderItem={({item}) => <EpisodeRow tvShowId={tvShowId} episode={item} />}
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
            <SeasonCheck tvShowId={tvShowId} season={season} />
          </>
        )
      }
      contentContainerClassName="pb-8"
      contentInsetAdjustmentBehavior="automatic"
    />
  );
}

/** The check that marks the season as watched or not, disabled while none of its Episodes is out. */
function SeasonCheck({tvShowId, season}: {tvShowId: string; season: MediaGroup}) {
  const {isWatched, label, actionLabel, toggle} = useMarkSeasonWatched(
    tvShowId,
    season,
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

/** The check that marks the Episode as watched or not. */
function EpisodeCheck({tvShowId, episode}: {tvShowId: string; episode: Media}) {
  const {isWatched, label, actionLabel, toggle} = useMarkEpisodeWatched(
    tvShowId,
    episode,
    message => {
      toast.error(message);
    },
  );
  const isDisabled = toggle === null;
  return (
    <Pressable
      accessibilityRole="checkbox"
      accessibilityLabel={label}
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

/** The circle of a check, as large as a finger needs. */
function WatchedCircle({isWatched, isDisabled}: {isWatched: boolean; isDisabled: boolean}) {
  const [mutedForeground, disabledForeground] = useCSSVariable([
    '--color-muted-foreground',
    '--color-disabled-foreground',
  ]);
  return (
    <View className="size-12 items-center justify-center">
      <WatchedSymbol
        isWatched={isWatched}
        color={String(isDisabled ? disabledForeground : mutedForeground)}
      />
    </View>
  );
}

/**
 * A TV Show Episode: its still, with how far the User got, its number, title, runtime and when it
 * comes out, and the watched check once it's out. An Episode in the Library plays when the row is
 * pressed, shows Play over its still, and has Download under its check. The still is grey before it
 * comes out. Its overview would crowd the list.
 */
function EpisodeRow({tvShowId, episode}: {tvShowId: string; episode: Media}) {
  const details = useEpisodeDetails(episode);
  const watched = useEpisodeWatchedPercent(tvShowId, episode.id);
  const notes = [details.runtime, details.releaseNote].filter(note => note !== null);

  /** Returns what the row says of the Episode, as a button once `onPress` plays it. */
  const summary = (onPress?: () => void, isLoading = false) => (
    // One stop for a TV's remote and for screen readers, which read it whole
    <Pressable
      accessible
      focusable
      accessibilityRole={onPress === undefined ? undefined : 'button'}
      accessibilityState={{busy: isLoading}}
      disabled={onPress === undefined}
      onPress={onPress}
      className="flex-1 flex-row items-start gap-4 py-2 pl-4 active:bg-pressed focus:bg-accent"
    >
      <View
        className={`aspect-video w-28 overflow-hidden rounded-md bg-accent ${
          details.isOut ? '' : 'opacity-60'
        }`}
      >
        {episode.image && <SizedImage image={episode.image} style={{flex: 1}} />}
        {onPress !== undefined && (
          <View className="absolute inset-0 items-center justify-center">
            {isLoading ? (
              <ActivityIndicator color="white" />
            ) : (
              <SymbolView
                name={{ios: 'play.circle.fill', android: 'play_circle'}}
                tintColor="white"
                size={32}
              />
            )}
          </View>
        )}
        {watched && <WatchedPercentBar watched={watched} />}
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
  );

  return (
    <View className="flex-row items-start pr-1">
      {details.canPlay ? (
        <PlayButton
          mediaId={episode.id}
          render={({press, isLoading}) => summary(press, isLoading)}
        />
      ) : (
        summary()
      )}
      {/* As wide without its buttons, so the rows' texts line up */}
      <View className="w-12">
        {details.isOut && <EpisodeCheck tvShowId={tvShowId} episode={episode} />}
        {CAN_DOWNLOAD && details.canPlay && (
          <EpisodeDownload mediaId={episode.id} number={details.number} />
        )}
      </View>
    </View>
  );
}

/** The icon that downloads the Episode with this number in its season, as large as a finger needs. */
function EpisodeDownload({mediaId, number}: {mediaId: string; number: number}) {
  const {t} = useTranslation('core');
  const mutedForeground = String(useCSSVariable('--color-muted-foreground'));
  return (
    <DownloadButton
      mediaId={mediaId}
      render={({press, isLoading}) => (
        <Pressable
          accessibilityRole="button"
          accessibilityLabel={t($ => $.core.downloads.downloadEpisode, {number})}
          accessibilityState={{busy: isLoading}}
          onPress={press}
          className="size-12 items-center justify-center rounded-full active:bg-pressed focus:bg-accent"
        >
          {isLoading ? (
            <ActivityIndicator color={mutedForeground} />
          ) : (
            <SymbolView
              name={{ios: 'arrow.down.circle', android: 'download'}}
              tintColor={mutedForeground}
              size={22}
            />
          )}
        </Pressable>
      )}
    />
  );
}
