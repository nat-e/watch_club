import {Button} from '@expo/ui';
import {
  type ContinueWatching,
  useContinueWatching,
} from '@watchclub/core/watch-progress/watch-progress';
import {useTranslation} from 'react-i18next';
import {ActivityIndicator, ScrollView, View} from 'react-native';
import {ForYouSection} from '@/components/home/for-you';
import {Message} from '@/components/message';
import {ContinueWatchingSections} from '@/components/watch-progress/continue-watching';

/**
 * Home, where signed-in Users land: what's up next for them, then what was addressed to them. Each
 * loads and fails on its own.
 */
export default function Home() {
  const continueWatching = useContinueWatching();
  const hasSpotlight = continueWatching.items.length > 0;
  return (
    <ScrollView
      // Under the translucent header of iOS
      contentInsetAdjustmentBehavior="automatic"
      // The spotlight goes up to the header
      contentContainerClassName={`gap-6 pb-8 ${hasSpotlight ? '' : 'pt-4'}`}
    >
      <ContinueWatchingContent continueWatching={continueWatching} />
      <ForYouSection />
    </ScrollView>
  );
}

/** Continue Watching, or a spinner or an error in its place. */
function ContinueWatchingContent({continueWatching}: {continueWatching: ContinueWatching}) {
  const {t} = useTranslation('core');
  switch (continueWatching.status) {
    case 'loading':
      return (
        <View className="items-center p-6">
          <ActivityIndicator accessibilityLabel={t($ => $.core.contents.loading)} />
        </View>
      );
    case 'failed':
      return (
        <Message text={t($ => $.core.errors.somethingWentWrong)}>
          <Button
            variant="outlined"
            label={t($ => $.core.controls.tryAgain)}
            onPress={continueWatching.retry}
          />
        </Message>
      );
    case 'done':
      return <ContinueWatchingSections continueWatching={continueWatching} />;
  }
}
