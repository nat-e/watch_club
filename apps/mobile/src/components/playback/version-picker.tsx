import {useVersionChoice, type VersionOption} from '@watchclub/core/playback/versions';
import {useTranslation} from 'react-i18next';
import {ActivityIndicator, Pressable, ScrollView, Text, View} from 'react-native';
import {useSafeAreaInsets} from 'react-native-safe-area-context';
import {StatusScreen} from '@/components/layouts/status-screen';
import {MainButton} from '@/components/main-button';

/**
 * The Versions of a Media to select from, the suggested one at first, and Play, which plays the
 * selected one and stays in view under them.
 */
export function VersionPicker({
  mediaId,
  onPlay,
}: {
  mediaId: string;
  onPlay: (mediaFileId: string) => void;
}) {
  const {t} = useTranslation('core');
  const insets = useSafeAreaInsets();
  const choice = useVersionChoice(mediaId);

  if (choice.status === 'loading') {
    return (
      <View className="flex-1 items-center justify-center">
        <ActivityIndicator accessibilityLabel={t($ => $.core.contents.loading)} />
      </View>
    );
  }
  if (choice.status === 'failed') {
    return (
      <StatusScreen
        description={choice.message}
        actions={[{label: t($ => $.core.controls.tryAgain), onPress: choice.retry}]}
      />
    );
  }

  const {options, selectedId, select, playLabel} = choice;
  return (
    // As wide as a phone at most, in the middle of a tablet
    <View className="mx-auto w-full max-w-xl flex-1">
      <ScrollView
        accessibilityRole="radiogroup"
        accessibilityLabel={t($ => $.core.player.chooseVersion)}
        contentInsetAdjustmentBehavior="automatic"
        className="flex-1"
        contentContainerClassName="gap-related p-4"
      >
        {options.map(option => (
          <VersionRadio
            key={option.mediaFileId}
            option={option}
            isSelected={option.mediaFileId === selectedId}
            onSelect={() => {
              select(option.mediaFileId);
            }}
          />
        ))}
      </ScrollView>
      <View className="items-center px-4 pt-3" style={{paddingBottom: Math.max(insets.bottom, 16)}}>
        <MainButton
          label={playLabel}
          onPress={() => {
            onPlay(selectedId);
          }}
        />
      </View>
    </View>
  );
}

/** A Version to select, with what tells it from the others. */
function VersionRadio({
  option,
  isSelected,
  onSelect,
}: {
  option: VersionOption;
  isSelected: boolean;
  onSelect: () => void;
}) {
  const {name, size, audioLanguages, fileName} = option;
  return (
    <Pressable
      accessibilityRole="radio"
      accessibilityState={{checked: isSelected}}
      onPress={onSelect}
      className={`flex-row items-center gap-3 rounded-control border px-4 py-3 active:bg-pressed focus:border-ring ${
        isSelected ? 'border-primary bg-secondary' : 'border-border'
      }`}
    >
      <View
        className={`size-5 items-center justify-center rounded-full border ${
          isSelected ? 'border-primary' : 'border-input'
        }`}
      >
        {isSelected && <View className="size-2.5 rounded-full bg-primary" />}
      </View>
      <View className="flex-1">
        <View className="flex-row items-baseline justify-between gap-2">
          <Text className="text-base font-semibold text-foreground">{name}</Text>
          <Text className="text-sm text-muted-foreground">{size}</Text>
        </View>
        {audioLanguages !== '' && <Text className="text-sm text-foreground">{audioLanguages}</Text>}
        <Text className="text-xs text-muted-foreground">{fileName}</Text>
      </View>
    </Pressable>
  );
}
