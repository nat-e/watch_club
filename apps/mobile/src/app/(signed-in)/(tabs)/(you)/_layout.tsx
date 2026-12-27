import {Stack} from 'expo-router';
import {useTranslation} from 'react-i18next';
import {TabStack} from '@/components/layouts/tab-stack';

// A link to My Requests or Settings, or to one of Settings' screens, opens You below it, for the
// back button
// biome-ignore lint/style/useNamingConvention: Expo Router reads this name
export const unstable_settings = {anchor: 'you'};

/**
 * You, and the pages that have no tab, which open over it under a header with their name, as do the
 * screens of Settings over Settings.
 */
export default function YouLayout() {
  const {t} = useTranslation(['mobile', 'core']);
  const you = t($ => $.mobile.you.title);
  const settings = t($ => $.core.settings.title);

  // Each screen names its back button after the screen below. iOS would read that screen's title
  // when the screen's own header changes, which, as the User changes their language, can come
  // before the screen below gets its new title
  return (
    <TabStack>
      <Stack.Screen name="you" options={{title: you}} />
      <Stack.Screen
        name="my-requests"
        options={{title: t($ => $.core.myRequests.title), headerBackTitle: you}}
      />
      <Stack.Screen name="settings/index" options={{title: settings, headerBackTitle: you}} />
      <Stack.Screen
        name="settings/language"
        options={{title: t($ => $.core.settings.language), headerBackTitle: settings}}
      />
      <Stack.Screen
        name="settings/audio"
        options={{title: t($ => $.core.settings.audio), headerBackTitle: settings}}
      />
      <Stack.Screen
        name="settings/password"
        options={{title: t($ => $.core.user.password), headerBackTitle: settings}}
      />
      <Stack.Screen
        name="settings/about"
        options={{title: t($ => $.core.settings.about), headerBackTitle: settings}}
      />
      <Stack.Screen
        name="settings/subtitles"
        options={{title: t($ => $.core.settings.subtitles), headerBackTitle: settings}}
      />
      {/* It edits a draft that its Done or Save saves, so it opens over Settings */}
      <Stack.Screen
        name="settings/languages-without-subtitles"
        options={{title: t($ => $.core.settings.languagesWithoutSubtitles), presentation: 'modal'}}
      />
    </TabStack>
  );
}
