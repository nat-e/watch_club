import closeIcon from '@expo/material-symbols/close.xml';
import {Button, Text} from '@expo/ui';
import {Stack, useNavigation} from 'expo-router';
import {useTranslation} from 'react-i18next';
import {Host} from '@/components/host';
import {ListScreen} from '@/components/layouts/list-screen';
import type {SheetAction, SheetScreenProps} from '@/components/layouts/sheet-screen';

/**
 * A screen of grouped rows whose choices apply at once, as Android presents them: a full screen
 * with × on the left of its top bar, which closes it, as going back does, and the action, if any,
 * on the right. Its route opens it with `presentation: 'modal'`.
 */
export function SheetScreen({children, action}: SheetScreenProps) {
  return (
    <>
      <SheetToolbar action={action} />
      <ListScreen>{children}</ListScreen>
    </>
  );
}

/**
 * The top bar of a screen whose choices apply at once, as Android presents it, for a screen that
 * isn't a list, such as a search: × on the left, which closes it, and the action, if any, on the
 * right.
 */
export function SheetToolbar({action}: {action?: SheetAction}) {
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
      {action && (
        <Stack.Toolbar placement="right" asChild>
          <Host matchContents>
            <Button variant="text" disabled={action.disabled} onPress={action.onPress}>
              <Text>{action.label}</Text>
            </Button>
          </Host>
        </Stack.Toolbar>
      )}
    </>
  );
}
