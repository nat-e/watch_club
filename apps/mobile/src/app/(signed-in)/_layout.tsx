import {Stack} from 'expo-router';
import {useTranslation} from 'react-i18next';

// A link to You or Settings opens the tabs below it, for the back button
// biome-ignore lint/style/useNamingConvention: Expo Router reads this name
export const unstable_settings = {anchor: '(tabs)'};

/**
 * The screens of signed-in Users: the tabs, then You and Settings, which open over them as full
 * pages, without the tab bar or the TV bar.
 */
export default function SignedInLayout() {
  const {t} = useTranslation(['mobile', 'core']);
  const you = t($ => $.mobile.you.title);
  const settings = t($ => $.core.settings.title);

  // Each screen names its back button after the screen below. iOS would read that screen's title
  // when the screen's own header changes, which, as the User changes their language, can come
  // before the screen below gets its new title
  return (
    <Stack>
      <Stack.Screen name="(tabs)" options={{headerShown: false}} />
      {/* The tabs have no title to name its back button after */}
      <Stack.Screen
        name="you"
        options={{title: you, headerBackTitle: t($ => $.core.controls.back)}}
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
    </Stack>
  );
}
