import {useQuery} from '@tanstack/react-query';
import {thumbnailAt} from '@watchclub/core/playback/thumbnails';
import {tvPlaybackQuery} from '@watchclub/core/playback-sessions/playback-session';
import {
  type Remote,
  type RemoteChoices,
  type UpNextVideo,
  useRemote,
  useUpNext,
} from '@watchclub/core/playback-sessions/remote';
import {SymbolView} from 'expo-symbols';
import {useState} from 'react';
import {useTranslation} from 'react-i18next';
import {ActivityIndicator, Pressable, ScrollView, Text, View} from 'react-native';
import {toast} from 'sonner-native';
import {useCSSVariable} from 'uniwind';
import {ChoiceChips} from '@/components/choice-chips';
import {StatusScreen} from '@/components/layouts/status-screen';
import {
  PlayOrPauseButton,
  SeekBar,
  SkipButton,
  VideoPicture,
} from '@/components/playback-sessions/tv-controls';

/**
 * The Remote, which controls what the TV plays: the main controls, then Up next or the settings,
 * the audio, the subtitles and the Quality, behind a switch. Empty while the User isn't on a TV.
 */
export function RemoteControl({
  onBrowse,
  onStopped,
}: {
  /** Leaves the Remote for something to play */
  onBrowse: () => void;
  /** Leaves the Remote once the User stopped casting */
  onStopped: () => void;
}) {
  const {t} = useTranslation('core');
  const remote = useRemote(showError);

  if (remote === undefined) {
    return (
      <View className="flex-1 items-center justify-center">
        <ActivityIndicator accessibilityLabel={t($ => $.core.contents.loading)} />
      </View>
    );
  }
  if (remote === null) {
    return (
      <StatusScreen
        title={t($ => $.core.remote.nothingPlaying)}
        description={t($ => $.core.remote.nothingPlayingDescription)}
        actions={[{label: t($ => $.core.remote.browse), onPress: onBrowse}]}
      />
    );
  }
  return (
    <ScrollView
      contentInsetAdjustmentBehavior="automatic"
      // As wide as a phone at most, in the middle of a tablet
      contentContainerClassName="mx-auto w-full max-w-xl gap-cluster py-4"
    >
      <NowPlaying remote={remote} onStopped={onStopped} />
      <UpNextAndSettings remote={remote} />
    </ScrollView>
  );
}

/** The Remote's title: the TV's name, under whether it plays or is paused. */
export function RemoteTitle() {
  const {t} = useTranslation('core');
  const {data: tv} = useQuery(tvPlaybackQuery);
  return (
    <View accessible accessibilityRole="header" className="items-center">
      {tv && (
        <Text className="text-xs text-muted-foreground">
          {tv.is_paused ? t($ => $.core.remote.pausedOn) : t($ => $.core.remote.playingOn)}
        </Text>
      )}
      <Text numberOfLines={1} className="text-base font-semibold text-foreground">
        {tv?.tv_name ?? t($ => $.core.remote.title)}
      </Text>
    </View>
  );
}

function showError(message: string) {
  toast.error(message);
}

/** The picture and titles of what the TV plays, its main controls and Stop casting. */
function NowPlaying({remote, onStopped}: {remote: Remote; onStopped: () => void}) {
  const {titles, image, thumbnails} = remote;
  const [draggedTo, setDraggedTo] = useState<number | null>(null);
  // The scene there, once the server made its Thumbnail
  const scene = draggedTo === null ? undefined : thumbnailAt(thumbnails, draggedTo);
  return (
    <View className="gap-group px-4">
      <View className="flex-row items-center gap-group">
        <VideoPicture image={image} scene={scene} width={112} className="rounded-control" />
        <View className="flex-1 gap-tight">
          <Text
            accessibilityRole="header"
            numberOfLines={2}
            className="text-base font-semibold text-foreground"
          >
            {titles.title}
          </Text>
          {titles.subtitle !== null && (
            <Text numberOfLines={1} className="text-sm text-muted-foreground">
              {titles.subtitle}
            </Text>
          )}
        </View>
      </View>
      <SeekBar remote={remote} draggedTo={draggedTo} onDrag={setDraggedTo} />
      <View className="flex-row items-center justify-center gap-cluster">
        <SkipButton remote={remote} direction="back" />
        <PlayOrPauseButton remote={remote} isLarge />
        <SkipButton remote={remote} direction="forward" />
      </View>
      <StopCastingButton remote={remote} onStopped={onStopped} />
    </View>
  );
}

function StopCastingButton({remote, onStopped}: {remote: Remote; onStopped: () => void}) {
  const {t} = useTranslation('core');
  const foreground = String(useCSSVariable('--color-foreground'));
  const {tvName, stopCasting} = remote;
  return (
    <Pressable
      accessibilityRole="button"
      accessibilityLabel={t($ => $.core.remote.stopCastingTo, {tv: tvName})}
      onPress={() => {
        void stopCasting().then(message => {
          if (message !== null) {
            toast.success(message);
            onStopped();
          }
        });
      }}
      className="h-touch-target flex-row items-center gap-related self-center rounded-full border border-border bg-secondary px-4 active:bg-pressed focus:border-ring"
    >
      <SymbolView
        name={{ios: 'stop.circle', android: 'stop_circle'}}
        tintColor={foreground}
        size={20}
      />
      <Text className="text-sm font-semibold text-foreground">
        {t($ => $.core.remote.stopCasting)}
      </Text>
    </Pressable>
  );
}

/** Up next or the settings, which a switch picks, or only the settings when nothing follows. */
function UpNextAndSettings({remote}: {remote: Remote}) {
  const {t} = useTranslation('core');
  const upNext = useUpNext(showError);
  const [picked, setPicked] = useState<'upNext' | 'settings'>('upNext');
  const hasUpNext = upNext.length > 0;

  return (
    <View className="gap-related">
      {hasUpNext ? (
        <ChoiceChips
          variant="pill"
          label={t($ => $.core.remote.sections)}
          options={[
            {value: 'upNext', label: t($ => $.core.remote.upNext)},
            {value: 'settings', label: t($ => $.core.player.settings)},
          ]}
          value={picked}
          onChange={setPicked}
        />
      ) : (
        <Text accessibilityRole="header" className="px-4 text-base font-semibold text-foreground">
          {t($ => $.core.player.settings)}
        </Text>
      )}
      {hasUpNext && picked === 'upNext' ? (
        upNext.map(video => <UpNextRow key={video.id} video={video} />)
      ) : (
        <Settings remote={remote} />
      )}
    </View>
  );
}

/** A video that plays next, which a press plays now. */
function UpNextRow({video}: {video: UpNextVideo}) {
  const {title, details, image, play} = video;
  return (
    <Pressable
      accessibilityRole="button"
      onPress={play}
      className="flex-row items-center gap-group px-4 py-2 active:bg-pressed focus:bg-accent"
    >
      <VideoPicture image={image} width={112} className="rounded-control" />
      <View className="flex-1 gap-tight">
        <Text numberOfLines={1} className="text-sm font-semibold text-foreground">
          {title}
        </Text>
        <Text numberOfLines={1} className="text-xs text-muted-foreground">
          {details}
        </Text>
      </View>
    </Pressable>
  );
}

function Settings({remote}: {remote: Remote}) {
  const {t} = useTranslation('core');
  return (
    <View className="gap-group">
      {remote.audio && <Setting label={t($ => $.core.player.audio)} choices={remote.audio} />}
      <Setting label={t($ => $.core.player.subtitles)} choices={remote.subtitles} />
      <Setting label={t($ => $.core.player.quality)} choices={remote.quality} />
    </View>
  );
}

/** The tracks or the Qualities, with the one that plays in pink, even when it's the only one. */
function Setting({label, choices}: {label: string; choices: RemoteChoices}) {
  const {options, selectedId, pick} = choices;
  return (
    <View>
      <Text className="px-4 text-sm font-semibold text-muted-foreground">{label}</Text>
      <ChoiceChips
        label={label}
        options={options.map(option => ({value: option.id, label: option.label}))}
        value={selectedId}
        onChange={pick}
      />
    </View>
  );
}
