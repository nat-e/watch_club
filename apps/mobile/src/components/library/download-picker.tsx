import {type DownloadOption, useDownloadChoice} from '@watchclub/core/library/downloads';
import {SymbolView} from 'expo-symbols';
import {useTranslation} from 'react-i18next';
import {ActivityIndicator, Pressable, ScrollView, View} from 'react-native';
import {useCSSVariable} from 'uniwind';
import {StatusScreen} from '@/components/layouts/status-screen';
import {useOpenDownload} from '@/components/library/download-button';
import {VideoFileSummary} from '@/components/library/video-file-summary';

/**
 * The files of a Media to download. Pressing one downloads it in the phone's browser and leaves the
 * list open, so that the User can come back for another.
 */
export function DownloadPicker({mediaId}: {mediaId: string}) {
  const {t} = useTranslation('core');
  const choice = useDownloadChoice(mediaId);
  const openDownload = useOpenDownload();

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

  return (
    <ScrollView
      contentInsetAdjustmentBehavior="automatic"
      className="flex-1"
      // As wide as a phone at most, in the middle of a tablet
      contentContainerClassName="mx-auto w-full max-w-xl gap-related p-4"
    >
      {choice.options.map(option => (
        <DownloadLink
          key={option.mediaFileId}
          option={option}
          onPress={() => {
            openDownload(option.url);
          }}
        />
      ))}
    </ScrollView>
  );
}

/** A file to download, with what tells it from the others. */
function DownloadLink({option, onPress}: {option: DownloadOption; onPress: () => void}) {
  const mutedForeground = useCSSVariable('--color-muted-foreground');
  return (
    <Pressable
      accessibilityRole="link"
      onPress={onPress}
      className="flex-row items-center gap-3 rounded-control border border-border px-4 py-3 active:bg-pressed focus:border-ring"
    >
      {/* An iPhone's screen reader would start each file with the symbol's name */}
      <View accessibilityElementsHidden importantForAccessibility="no-hide-descendants">
        <SymbolView
          name={{ios: 'arrow.down.circle', android: 'download'}}
          tintColor={String(mutedForeground)}
          size={20}
        />
      </View>
      <VideoFileSummary details={option} partNames={option.partNames} />
    </Pressable>
  );
}
