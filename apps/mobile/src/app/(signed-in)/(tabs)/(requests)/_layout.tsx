import {useQueryClient} from '@tanstack/react-query';
import {markRequestsSeen, reloadMyRequests} from '@watchclub/core/requests/requests';
import {Stack, useFocusEffect} from 'expo-router';
import {useCallback} from 'react';
import {useTranslation} from 'react-i18next';
import {TabStack} from '@/components/layouts/tab-stack';

/**
 * My Requests, under a header with its name. They reload each time the tab comes into view, and
 * leaving it saves that the User saw the Unseen ones.
 */
export default function RequestsLayout() {
  const {t} = useTranslation('core');
  const queryClient = useQueryClient();

  // Native tabs stay loaded while the User is elsewhere, so My Requests never opens again nor closes
  useFocusEffect(
    useCallback(() => {
      void reloadMyRequests(queryClient);
      return () => {
        void markRequestsSeen(queryClient);
      };
    }, [queryClient]),
  );

  return (
    <TabStack>
      <Stack.Screen name="my-requests" options={{title: t($ => $.core.myRequests.title)}} />
    </TabStack>
  );
}
