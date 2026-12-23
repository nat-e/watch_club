import {Stack} from 'expo-router';
import {useTranslation} from 'react-i18next';
import {TabStack} from '@/components/layouts/tab-stack';

/** Home's screens, under a header with their name. */
export default function HomeLayout() {
  const {t} = useTranslation('core');

  return (
    <TabStack>
      <Stack.Screen name="index" options={{title: t($ => $.core.home.title)}} />
    </TabStack>
  );
}
