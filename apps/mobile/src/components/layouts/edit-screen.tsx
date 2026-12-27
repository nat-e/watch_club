import {Stack, useNavigation} from 'expo-router';
import type {ReactNode} from 'react';
import {useTranslation} from 'react-i18next';
import {ListScreen} from '@/components/layouts/list-screen';

/** The draft an `EditScreen` edits, and how it saves it. */
export interface EditScreenProps {
  /** Saves the draft, and rejects when that fails, which the caller shows */
  save: () => Promise<unknown>;
  /** Whether the draft can be saved now, such as not while a save is running */
  canSave: boolean;
  /** The label of the button that saves, when it does more than save, such as Recommend */
  saveLabel?: string;
  /** The `FieldGroup.Section`s that edit the draft */
  children: ReactNode;
}

/**
 * A screen of grouped rows that edit a draft, as iOS presents a short task: a sheet with Cancel and
 * Done. Done saves the draft and closes the sheet; Cancel, or swiping the sheet down, drops it. Its
 * route opens it with `presentation: 'modal'`.
 */
export function EditScreen({save, canSave, saveLabel, children}: EditScreenProps) {
  const {t} = useTranslation('mobile');
  const navigation = useNavigation();
  // Unless the User already left, such as by swiping the sheet down while it saved
  const close = () => {
    if (navigation.isFocused()) {
      navigation.goBack();
    }
  };

  return (
    <>
      <Stack.Toolbar placement="left">
        <Stack.Toolbar.Button onPress={close}>
          {t($ => $.mobile.editScreen.cancel)}
        </Stack.Toolbar.Button>
      </Stack.Toolbar>
      <Stack.Toolbar placement="right">
        <Stack.Toolbar.Button
          variant="done"
          disabled={!canSave}
          onPress={() => {
            save().then(close, () => {
              // The caller shows the failure, and the sheet stays open
            });
          }}
        >
          {saveLabel ?? t($ => $.mobile.editScreen.done)}
        </Stack.Toolbar.Button>
      </Stack.Toolbar>
      <ListScreen>{children}</ListScreen>
    </>
  );
}
