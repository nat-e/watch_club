import type {AudioTrackChoice} from '@watchclub/api';
import {useEvent} from 'expo';
import {SymbolView} from 'expo-symbols';
import type {AudioTrack, SubtitleTrack, VideoPlayer} from 'expo-video';
import {useTranslation} from 'react-i18next';
import {Modal, Pressable, ScrollView, Text, useWindowDimensions, View} from 'react-native';
import {useSafeAreaInsets} from 'react-native-safe-area-context';
import {useCSSVariable} from 'uniwind';
import {pickableSubtitles, playingAudioTrack, trackLabel} from '@/components/playback/tracks';

/**
 * The sheet that picks the audio and the subtitles of the video in the phone's Player: one list under
 * the other, or side by side in landscape.
 */
export function TrackSheet({
  player,
  audioTracks: streamAudioTracks,
  onClose,
}: {
  player: VideoPlayer;
  /** The stream's, with their forced subtitles, which show as Off */
  audioTracks: readonly AudioTrackChoice[];
  onClose: () => void;
}) {
  const {t} = useTranslation('core');
  const insets = useSafeAreaInsets();
  const {width, height} = useWindowDimensions();
  const isLandscape = width > height;

  const {availableAudioTracks: audioTracks} = useEvent(player, 'availableAudioTracksChange', {
    availableAudioTracks: player.availableAudioTracks,
  });
  const {availableSubtitleTracks: subtitleTracks} = useEvent(
    player,
    'availableSubtitleTracksChange',
    {availableSubtitleTracks: player.availableSubtitleTracks},
  );
  const {audioTrack} = useEvent(player, 'audioTrackChange', {audioTrack: player.audioTrack});
  const {subtitleTrack} = useEvent(player, 'subtitleTrackChange', {
    subtitleTrack: player.subtitleTrack,
  });
  const subtitleOptions = pickableSubtitles(streamAudioTracks, subtitleTracks).map(track => ({
    key: trackKey(track),
    label: trackLabel(track),
    track,
  }));
  const shownKey = subtitleTrack && trackKey(subtitleTrack);
  const pickedOption = subtitleOptions.find(option => option.key === shownKey);
  const playingTrack = playingAudioTrack({audioTrack, availableAudioTracks: audioTracks});

  return (
    <Modal
      transparent
      animationType="fade"
      statusBarTranslucent
      navigationBarTranslucent
      supportedOrientations={['portrait', 'landscape']}
      onRequestClose={onClose}
    >
      <View className="flex-1 justify-end" accessibilityViewIsModal>
        <Pressable
          accessibilityRole="button"
          accessibilityLabel={t($ => $.core.controls.close)}
          onPress={onClose}
          className="absolute inset-0 bg-black/50"
        />
        <View
          // As wide as a phone at most, or as two lists in landscape
          className={`mx-auto w-full rounded-t-2xl bg-popover pt-2 ${isLandscape ? 'max-w-2xl' : 'max-w-xl'}`}
          style={{maxHeight: '85%'}}
        >
          <ScrollView
            contentContainerClassName={`px-2 ${isLandscape ? 'flex-row gap-group' : ''}`}
            contentContainerStyle={{paddingBottom: Math.max(insets.bottom, 16)}}
          >
            {audioTracks.length > 0 && (
              <TrackList
                title={t($ => $.core.player.audio)}
                options={audioTracks.map(track => ({
                  key: trackKey(track),
                  label: trackLabel(track),
                  track,
                }))}
                selectedKey={playingTrack && trackKey(playingTrack)}
                onSelect={track => {
                  player.audioTrack = track;
                }}
              />
            )}
            <TrackList
              title={t($ => $.core.player.subtitles)}
              options={[
                {key: null, label: t($ => $.core.player.subtitlesOff), track: null},
                ...subtitleOptions,
              ]}
              selectedKey={pickedOption?.key ?? null}
              onSelect={track => {
                player.subtitleTrack = track;
              }}
            />
          </ScrollView>
        </View>
      </View>
    </Modal>
  );
}

/** Returns what tells a track from the others: only Android's have IDs. */
function trackKey({id, language, label, name}: AudioTrack | SubtitleTrack): string {
  return JSON.stringify([id, language, label, name]);
}

/** A track to pick, or no subtitles, whose key is null. */
interface TrackOption<Track> {
  key: string | null;
  label: string;
  track: Track;
}

/** The tracks of a kind, with a checkmark on the one that plays. */
function TrackList<Track>({
  title,
  options,
  selectedKey,
  onSelect,
}: {
  title: string;
  options: Array<TrackOption<Track>>;
  selectedKey: string | null;
  onSelect: (track: Track) => void;
}) {
  const primary = String(useCSSVariable('--color-primary'));
  return (
    <View className="shrink grow" accessibilityRole="radiogroup" accessibilityLabel={title}>
      <Text
        accessibilityRole="header"
        className="px-2 pt-2 pb-1 font-semibold text-muted-foreground text-sm"
      >
        {title}
      </Text>
      {options.map(({key, label, track}) => {
        const isSelected = key === selectedKey;
        return (
          <Pressable
            key={key}
            accessibilityRole="radio"
            accessibilityState={{checked: isSelected}}
            onPress={() => {
              onSelect(track);
            }}
            className="min-h-touch-target flex-row items-center gap-group rounded-control px-2 active:bg-pressed"
          >
            <View className="size-5 items-center justify-center">
              {isSelected && (
                <SymbolView
                  name={{ios: 'checkmark', android: 'check'}}
                  tintColor={primary}
                  size={20}
                />
              )}
            </View>
            <Text className="shrink text-base text-popover-foreground">{label}</Text>
          </Pressable>
        );
      })}
    </View>
  );
}
