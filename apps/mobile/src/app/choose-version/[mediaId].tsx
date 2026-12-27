import closeIcon from '@expo/material-symbols/close.xml';
import {type Href, router, Stack, useLocalSearchParams} from 'expo-router';
import {useRef} from 'react';
import {useTranslation} from 'react-i18next';
import {Platform} from 'react-native';
import {VersionPicker} from '@/components/playback/version-picker';
import {goBackOrHome} from '@/navigation';

/** The time iOS takes at most to slide the sheet out, which it doesn't tell the end of */
const SHEET_CLOSING_MS = 700;

/** The Versions of a Media, which Play opens over any screen when there are several. */
export default function ChooseVersion() {
  const {t} = useTranslation('core');
  const {mediaId} = useLocalSearchParams<{mediaId: string}>();
  const playOnceClosed = usePlayOnceClosed();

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
      <VersionPicker mediaId={mediaId} onPlay={playOnceClosed} />
    </>
  );
}

/**
 * Returns the function that plays a Media File in the sheet's place: it closes the sheet, then opens
 * the Player, and leaving the Player goes back to where the User pressed Play.
 */
function usePlayOnceClosed(): (mediaFileId: string) => void {
  const isClosing = useRef(false);

  return mediaFileId => {
    // A double tap on Play opens one Player
    if (isClosing.current) {
      return;
    }
    isClosing.current = true;

    const player: Href = {pathname: '/watch/[mediaFileId]', params: {mediaFileId}};
    if (Platform.OS !== 'ios') {
      router.replace(player);
      return;
    }

    // On a TV, the Player opens the Remote at once, and iOS breaks the header of a sheet that opens
    // while another one slides out: the Remote then can't close. No screen gets a `transitionEnd`
    // when this one is gone, as it already left the stack, and the one under a sheet never hid
    goBackOrHome();
    setTimeout(() => {
      router.push(player);
    }, SHEET_CLOSING_MS);
  };
}
