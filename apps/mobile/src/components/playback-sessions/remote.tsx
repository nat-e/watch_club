import {useQuery} from '@tanstack/react-query';
import {thumbnailAt} from '@watchclub/core/playback/thumbnails';
import {remotePlaybackQuery} from '@watchclub/core/playback-sessions/playback-session';
import {
  type Remote,
  type RemoteChoices,
  type UpNextVideo,
  useRemote,
  useUpNext,
} from '@watchclub/core/playback-sessions/remote';
import {reportedPlaybackOnScreen} from '@watchclub/core/problem-reports/problem-reports';
import {SymbolView, type SymbolViewProps} from 'expo-symbols';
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
import {openReportProblem} from '@/components/problem-reports/report-problem-route';

/**
 * The Remote, which controls what the User's TV, or their Player in a browser, plays: the main
 * controls, then Up next or the settings, the audio, the subtitles and the Quality, behind a switch.
 * Empty without a Screen to control.
 */
export function RemoteControl({
  onBrowse,
  onStopped,
  onWatchHere,
}: {
  /** Leaves the Remote for something to play */
  onBrowse: () => void;
  /** Leaves the Remote once the User stopped casting */
  onStopped: () => void;
  /** Plays the Media File on this device, from this second */
  onWatchHere: (mediaFileId: string, positionSeconds: number) => void;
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
      <NowPlaying remote={remote} onStopped={onStopped} onWatchHere={onWatchHere} />
      <UpNextAndSettings remote={remote} />
    </ScrollView>
  );
}

/** The Remote's title: the Screen's name, under whether it plays or is paused. */
export function RemoteTitle() {
  const {t} = useTranslation('core');
  const {data: playing} = useQuery(remotePlaybackQuery);
  return (
    <View accessible accessibilityRole="header" className="items-center">
      {playing && (
        <Text className="text-xs text-muted-foreground">
          {playing.is_paused ? t($ => $.core.remote.pausedOn) : t($ => $.core.remote.playingOn)}
        </Text>
      )}
      <Text numberOfLines={1} className="text-base font-semibold text-foreground">
        {playing?.screen_name ?? t($ => $.core.remote.title)}
      </Text>
    </View>
  );
}

function showError(message: string) {
  toast.error(message);
}

/**
 * The picture and titles of what the Screen plays, its main controls, Stop casting on a TV or Watch
 * here for a Player, and Report a problem, which doesn't pause the Screen.
 */
function NowPlaying({
  remote,
  onStopped,
  onWatchHere,
}: {
  remote: Remote;
  onStopped: () => void;
  onWatchHere: (mediaFileId: string, positionSeconds: number) => void;
}) {
  const {t} = useTranslation('core');
  const {screenName, titles, image, thumbnails, stopCasting} = remote;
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
      <View className="flex-row flex-wrap justify-center gap-related">
        {remote.isOnTv ? (
          <PillButton
            label={t($ => $.core.remote.stopCasting)}
            accessibilityLabel={t($ => $.core.remote.stopCastingTo, {tv: screenName})}
            symbol={{ios: 'stop.circle', android: 'stop_circle'}}
            onPress={() => {
              void stopCasting().then(message => {
                if (message !== null) {
                  toast.success(message);
                  onStopped();
                }
              });
            }}
          />
        ) : (
          <PillButton
            label={t($ => $.core.remote.watchHere)}
            symbol={{ios: 'play.circle', android: 'play_circle'}}
            onPress={() => {
              onWatchHere(remote.mediaFileId, remote.currentPosition());
            }}
          />
        )}
        <PillButton
          label={t($ => $.core.reportProblem.title)}
          symbol={{ios: 'flag', android: 'flag'}}
          onPress={() => {
            openReportProblem(reportedPlaybackOnScreen(remote));
          }}
        />
      </View>
    </View>
  );
}

/** A button under the main controls, with its symbol and its name. */
function PillButton({
  label,
  accessibilityLabel = label,
  symbol,
  onPress,
}: {
  label: string;
  /** The name that screen readers say, when it says more than the label */
  accessibilityLabel?: string;
  symbol: SymbolViewProps['name'];
  onPress: () => void;
}) {
  const foreground = String(useCSSVariable('--color-foreground'));
  return (
    <Pressable
      accessibilityRole="button"
      accessibilityLabel={accessibilityLabel}
      onPress={onPress}
      className="h-touch-target flex-row items-center gap-related rounded-full border border-border bg-secondary px-4 active:bg-pressed focus:border-ring"
    >
      <SymbolView name={symbol} tintColor={foreground} size={20} />
      <Text className="text-sm font-semibold text-foreground">{label}</Text>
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
      {remote.quality && <Setting label={t($ => $.core.player.quality)} choices={remote.quality} />}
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
