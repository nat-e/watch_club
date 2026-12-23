import {useContinueWatching} from '@watchclub/core/watch-progress/watch-progress';
import {useTranslation} from 'react-i18next';
import {ActivityIndicator, ScrollView, View} from 'react-native';
import {StatusScreen} from '@/components/layouts/status-screen';
import {ContinueWatchingSections} from '@/components/watch-progress/continue-watching';

/** Home, where signed-in Users land: what's up next for them. */
export default function Home() {
  const {t} = useTranslation('core');
  const continueWatching = useContinueWatching();

  switch (continueWatching.status) {
    case 'loading':
      return (
        <View className="flex-1 items-center justify-center">
          <ActivityIndicator accessibilityLabel={t($ => $.core.contents.loading)} />
        </View>
      );
    case 'failed':
      return (
        <StatusScreen
          description={t($ => $.core.errors.somethingWentWrong)}
          actions={[{label: t($ => $.core.controls.tryAgain), onPress: continueWatching.retry}]}
        />
      );
    case 'done':
      break;
  }
  return (
    <ScrollView
      // Under the translucent header of iOS
      contentInsetAdjustmentBehavior="automatic"
      contentContainerClassName="gap-6 pb-8"
    >
      <ContinueWatchingSections continueWatching={continueWatching} />
    </ScrollView>
  );
}
