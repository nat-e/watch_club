import arrowDownIcon from '@expo/material-symbols/keyboard_arrow_down.xml';
import {router, Stack} from 'expo-router';
import {useTranslation} from 'react-i18next';
import {Platform} from 'react-native';
import {RemoteControl, RemoteTitle} from '@/components/playback-sessions/remote';
import {goBackOrHome} from '@/navigation';

/** The Remote's screen, which the bar opens over any tab, and Play when it plays on another Screen. */
export default function RemoteScreen() {
  const {t} = useTranslation('core');

  return (
    <>
      <Stack.Screen
        options={{
          title: t($ => $.core.remote.title),
          headerTitle: () => <RemoteTitle />,
          headerTitleAlign: 'center',
        }}
      />
      <Stack.Toolbar placement="left">
        <Stack.Toolbar.Button
          icon={Platform.OS === 'ios' ? 'chevron.down' : arrowDownIcon}
          accessibilityLabel={t($ => $.core.remote.close)}
          onPress={goBackOrHome}
        />
      </Stack.Toolbar>
      <RemoteControl
        // Both go back to the tabs under the Remote, rather than open them over it
        onBrowse={() => {
          router.dismissTo('/browse');
        }}
        onStopped={() => {
          router.dismissTo('/');
        }}
        onWatchHere={mediaFileId => {
          // Replaces the Remote, which then has nothing to control
          router.replace({
            pathname: '/watch/[mediaFileId]',
            params: {mediaFileId, takeOver: 'true'},
          });
        }}
      />
    </>
  );
}
