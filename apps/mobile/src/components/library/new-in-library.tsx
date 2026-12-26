import {Button} from '@expo/ui';
import {useInstanceName} from '@watchclub/core/instance';
import {type NewInLibraryRow, useNewInLibrary} from '@watchclub/core/library/new-in-library';
import {router} from 'expo-router';
import {useTranslation} from 'react-i18next';
import {Text, View} from 'react-native';
import {LibraryPoster} from '@/components/library/library-poster';
import {Message} from '@/components/message';
import {ScrollRow} from '@/components/scroll-row';

/** The width of the posters, in points */
const POSTER_WIDTH = 112;

/**
 * The rows of what's new in the Library on Home, as on the web app: posters that scroll sideways, or
 * an invitation to request something while the Library is empty. Nothing while it loads.
 */
export function NewInLibrarySection() {
  const {t} = useTranslation('core');
  const {status, rows, retry} = useNewInLibrary();

  switch (status) {
    case 'loading':
      return null;
    case 'failed':
      return (
        <Message text={t($ => $.core.errors.somethingWentWrong)}>
          <Button variant="outlined" label={t($ => $.core.controls.tryAgain)} onPress={retry} />
        </Message>
      );
    case 'done':
      break;
  }
  if (rows.length === 0) {
    return <EmptyLibrary />;
  }
  return rows.map(row => <PosterRow key={row.id} row={row} />);
}

/** A row of what's new in the Library, under its heading. */
function PosterRow({row}: {row: NewInLibraryRow}) {
  return (
    <View className="gap-3">
      <Text accessibilityRole="header" className="px-4 font-heading text-xl text-foreground">
        {row.title}
      </Text>
      <ScrollRow contentContainerClassName="gap-4 px-4">
        {row.contents.map(content => (
          <LibraryPoster key={content.id} content={content} width={POSTER_WIDTH} />
        ))}
      </ScrollRow>
    </View>
  );
}

/** The message Home shows while the Library is empty: what to request, and a button to Browse. */
function EmptyLibrary() {
  const {t} = useTranslation('core');
  const instanceName = useInstanceName();
  return (
    <Message
      title={t($ => $.core.home.emptyLibrary, {name: instanceName})}
      text={t($ => $.core.home.emptyLibraryDescription)}
    >
      <Button
        variant="filled"
        label={t($ => $.core.browse.title)}
        onPress={() => {
          router.navigate('/browse');
        }}
      />
    </Message>
  );
}
