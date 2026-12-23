import {ScrollView} from 'react-native';
import {ContinueWatchingSections} from '@/components/watch-progress/continue-watching';

/** Home, where signed-in Users land: what's up next for them. */
export default function Home() {
  return (
    <ScrollView
      // Under the translucent header of iOS
      contentInsetAdjustmentBehavior="automatic"
      contentContainerClassName="gap-6 pb-8"
    >
      <ContinueWatchingSections />
    </ScrollView>
  );
}
