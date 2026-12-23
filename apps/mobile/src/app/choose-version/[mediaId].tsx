import closeIcon from '@expo/material-symbols/close.xml';
import {router, Stack, useLocalSearchParams} from 'expo-router';
import {useTranslation} from 'react-i18next';
import {Platform} from 'react-native';
import {VersionPicker} from '@/components/playback/version-picker';
import {goBackOrHome} from '@/navigation';

/** The Versions of a Media, which Play opens over any screen when there are several. */
export default function ChooseVersion() {
  const {t} = useTranslation('core');
  const {mediaId} = useLocalSearchParams<{mediaId: string}>();

  return (
    <>
      <Stack.Screen options={{title: t($ => $.core.player.chooseVersion)}} />
      <Stack.Toolbar placement="left">
        <Stack.Toolbar.Button
          icon={Platform.OS === 'ios' ? 'xmark' : closeIcon}
          accessibilityLabel={t($ => $.core.controls.close)}
          onPress={goBackOrHome}
        />
      </Stack.Toolbar>
      <VersionPicker
        mediaId={mediaId}
        onPlay={mediaFileId => {
          // In the sheet's place: leaving the Player goes back to where the User pressed Play
          router.replace({pathname: '/watch/[mediaFileId]', params: {mediaFileId}});
        }}
      />
    </>
  );
}
