import {Stack} from 'expo-router';
import {useTranslation} from 'react-i18next';
import {TabStack} from '@/components/layouts/tab-stack';

/** My Requests, under a header with its name. */
export default function RequestsLayout() {
  const {t} = useTranslation('core');

  return (
    <TabStack>
      <Stack.Screen name="my-requests" options={{title: t($ => $.core.myRequests.title)}} />
    </TabStack>
  );
}
