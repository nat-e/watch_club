import {useQueryClient} from '@tanstack/react-query';
import {reloadForYou} from '@watchclub/core/home/for-you';
import {reloadNewInLibrary} from '@watchclub/core/library/new-in-library';
import {Stack, useFocusEffect} from 'expo-router';
import {useCallback} from 'react';
import {useTranslation} from 'react-i18next';
import {TabStack} from '@/components/layouts/tab-stack';

/**
 * Home's screens, under a header with their name. For You and what's new in the Library reload
 * each time the tab comes into view.
 */
export default function HomeLayout() {
  const {t} = useTranslation('core');
  const queryClient = useQueryClient();

  // Native tabs stay loaded while the User is elsewhere, where friends can recommend them Content
  // and new Content can join the Library
  useFocusEffect(
    useCallback(() => {
      void reloadForYou(queryClient);
      void reloadNewInLibrary(queryClient);
    }, [queryClient]),
  );

  return (
    <TabStack>
      <Stack.Screen name="index" options={{title: t($ => $.core.home.title)}} />
    </TabStack>
  );
}
