import closeIcon from '@expo/material-symbols/close.xml';
import {Button, Text} from '@expo/ui';
import {Stack, useNavigation} from 'expo-router';
import {useTranslation} from 'react-i18next';
import {Host} from '@/components/host';
import {ListScreen} from '@/components/layouts/list-screen';
import type {SheetScreenProps} from '@/components/layouts/sheet-screen';

/**
 * A screen of grouped rows whose choices apply at once, as Android presents them: a full screen
 * with × on the left of its top bar, which closes it, as going back does, and the action on the
 * right. Its route opens it with `presentation: 'modal'`.
 */
export function SheetScreen({children, action}: SheetScreenProps) {
  const {t} = useTranslation('core');
  const navigation = useNavigation();

  return (
    <>
      <Stack.Toolbar placement="left">
        <Stack.Toolbar.Button
          icon={closeIcon}
          accessibilityLabel={t($ => $.core.controls.close)}
          onPress={() => {
            navigation.goBack();
          }}
        />
      </Stack.Toolbar>
      {/* A text button, as the toolbar's own buttons only show icons on Android */}
      <Stack.Toolbar placement="right" asChild>
        <Host matchContents>
          <Button variant="text" disabled={action.disabled} onPress={action.onPress}>
            <Text>{action.label}</Text>
          </Button>
        </Host>
      </Stack.Toolbar>
      <ListScreen>{children}</ListScreen>
    </>
  );
}
