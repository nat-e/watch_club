import closeIcon from '@expo/material-symbols/close.xml';
import {Stack, useLocalSearchParams} from 'expo-router';
import {useTranslation} from 'react-i18next';
import {Platform} from 'react-native';
import {DownloadPicker} from '@/components/library/download-picker';
import {goBackOrHome} from '@/navigation';

/** The files of a Media, which Download opens over any screen when there are several. */
export default function ChooseDownload() {
  const {t} = useTranslation('core');
  const {mediaId} = useLocalSearchParams<{mediaId: string}>();

  return (
    <>
      <Stack.Screen options={{title: t($ => $.core.downloads.chooseFile)}} />
      <Stack.Toolbar placement="left">
        <Stack.Toolbar.Button
          icon={Platform.OS === 'ios' ? 'xmark' : closeIcon}
          accessibilityLabel={t($ => $.core.controls.close)}
          onPress={goBackOrHome}
        />
      </Stack.Toolbar>
      <DownloadPicker mediaId={mediaId} />
    </>
  );
}
