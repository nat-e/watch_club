import backIcon from '@expo/material-symbols/arrow_back.xml';
import closeIcon from '@expo/material-symbols/close.xml';
import {useReadBook} from '@watchclub/core/kindles/read-book';
import {Stack, useLocalSearchParams} from 'expo-router';
import {useTranslation} from 'react-i18next';
import {Platform} from 'react-native';
import {BookFiles} from '@/components/kindles/book-files';
import {KindleSetup} from '@/components/kindles/kindle-setup';
import {goBackOrHome} from '@/navigation';

/**
 * The sheet that Read opens over any screen: the Book's files, each to send to a Kindle or to
 * download, or how to connect a Kindle, once the User sends a file without having one.
 */
export default function ReadBook() {
  const {t} = useTranslation('core');
  const {mediaId, title} = useLocalSearchParams<{mediaId: string; title: string}>();
  const readBook = useReadBook(mediaId);

  if (readBook.status === 'connecting') {
    return (
      <>
        <Stack.Screen options={{title: t($ => $.core.kindles.connectTitle)}} />
        <Stack.Toolbar placement="left">
          <Stack.Toolbar.Button
            icon={Platform.OS === 'ios' ? 'chevron.left' : backIcon}
            accessibilityLabel={t($ => $.core.controls.back)}
            onPress={readBook.goBack}
          />
        </Stack.Toolbar>
        <KindleSetup
          senderAddress={readBook.senderAddress}
          submitLabel={t($ => $.core.kindles.connectAndSend)}
          onConnected={readBook.sendTo}
        />
      </>
    );
  }
  return (
    <>
      <Stack.Screen options={{title}} />
      <Stack.Toolbar placement="left">
        <Stack.Toolbar.Button
          icon={Platform.OS === 'ios' ? 'xmark' : closeIcon}
          accessibilityLabel={t($ => $.core.controls.close)}
          onPress={goBackOrHome}
        />
      </Stack.Toolbar>
      <BookFiles readBook={readBook} />
    </>
  );
}
