import {Stack} from 'expo-router';
import {useTranslation} from 'react-i18next';
import {useAppUpdateMessage} from '@/app-update';
import {routeNameBelow} from '@/navigation';

// A link to You or Settings opens the tabs below it, for the back button
// biome-ignore lint/style/useNamingConvention: Expo Router reads this name
export const unstable_settings = {anchor: '(tabs)'};

/**
 * The screens of signed-in Users: the tabs, then You and Settings, which open over them as full
 * pages, without the tab bar or the Screen bar. The update message shows over them.
 */
export default function SignedInLayout() {
  const {t} = useTranslation(['mobile', 'core']);
  useAppUpdateMessage();
  const you = t($ => $.mobile.you.title);
  const settings = t($ => $.core.settings.title);
  // Of the back button that leads to the route: the tabs have no title to show
  const backTitle = (routeName?: string) => {
    switch (routeName) {
      case 'you':
        return you;
      case 'settings/index':
        return settings;
      default:
        return t($ => $.core.controls.back);
    }
  };

  return (
    <Stack
      screenOptions={({navigation, route}) => ({
        // Set here, as iOS would read the title of the screen below when this screen's own header
        // changes, which, as the User changes their language, can come before the screen below gets
        // its new title
        headerBackTitle: backTitle(routeNameBelow(navigation.getState(), route)),
      })}
    >
      <Stack.Screen name="(tabs)" options={{headerShown: false}} />
      <Stack.Screen name="you" options={{title: you}} />
      <Stack.Screen name="settings/index" options={{title: settings}} />
      <Stack.Screen name="settings/language" options={{title: t($ => $.core.settings.language)}} />
      <Stack.Screen name="settings/audio" options={{title: t($ => $.core.settings.audio)}} />
      <Stack.Screen
        name="settings/kindles/add"
        options={{title: t($ => $.core.kindles.connectTitle)}}
      />
      <Stack.Screen name="settings/password" options={{title: t($ => $.core.user.password)}} />
      <Stack.Screen name="settings/about" options={{title: t($ => $.core.settings.about)}} />
      <Stack.Screen
        name="settings/subtitles"
        options={{title: t($ => $.core.settings.subtitles)}}
      />
      {/* These edit a draft that their Done or Save saves, so they open over Settings */}
      <Stack.Screen
        name="settings/kindles/[id]"
        options={{title: t($ => $.core.kindles.editTitle), presentation: 'modal'}}
      />
      <Stack.Screen
        name="settings/languages-without-subtitles"
        options={{title: t($ => $.core.settings.languagesWithoutSubtitles), presentation: 'modal'}}
      />
    </Stack>
  );
}
