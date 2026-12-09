import {Stack, useNavigation} from 'expo-router';
import type {ReactNode} from 'react';
import {useTranslation} from 'react-i18next';
import {ListScreen} from '@/components/layouts/list-screen';

/** An action of a `SheetScreen`'s bar, such as one that clears its choices. */
export interface SheetAction {
  label: string;
  onPress: () => void;
  disabled?: boolean;
}

/** The rows of a `SheetScreen`, and its action. */
export interface SheetScreenProps {
  /** The `FieldGroup.Section`s, whose choices apply at once */
  children: ReactNode;
  action: SheetAction;
}

/**
 * A screen of grouped rows whose choices apply at once, as iOS presents them: a sheet with the
 * action on the left and Done, which closes it, on the right. Its route opens it with
 * `presentation: 'modal'`.
 */
export function SheetScreen({children, action}: SheetScreenProps) {
  const {t} = useTranslation('mobile');
  const navigation = useNavigation();

  return (
    <>
      <Stack.Toolbar placement="left">
        <Stack.Toolbar.Button disabled={action.disabled} onPress={action.onPress}>
          {action.label}
        </Stack.Toolbar.Button>
      </Stack.Toolbar>
      <Stack.Toolbar placement="right">
        <Stack.Toolbar.Button
          variant="done"
          onPress={() => {
            navigation.goBack();
          }}
        >
          {t($ => $.mobile.editScreen.done)}
        </Stack.Toolbar.Button>
      </Stack.Toolbar>
      <ListScreen>{children}</ListScreen>
    </>
  );
}
