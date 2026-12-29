import {FieldGroup, ListItem, Text, TextInput} from '@expo/ui';
import {useMutation, useQuery} from '@tanstack/react-query';
import type {Kindle} from '@watchclub/api';
import {
  kindlesQuery,
  removeKindleMutation,
  useEditKindleFormOptions,
} from '@watchclub/core/kindles/kindles';
import {useLocalSearchParams, useNavigation} from 'expo-router';
import {useRef} from 'react';
import {useTranslation} from 'react-i18next';
import {toast} from 'sonner-native';
import {useCSSVariable} from 'uniwind';
import {useAppForm} from '@/components/forms/form';
import {TEXT_FIELD_PROPS} from '@/components/forms/text-field-purpose';
import {Feedback} from '@/components/text';

/** A Kindle of the User, to change or to remove, which opens over Settings. */
export default function EditKindle() {
  const {id} = useLocalSearchParams<{id: string}>();
  const {data} = useQuery(kindlesQuery);
  // Settings lists it, so it's there unless it's gone meanwhile
  const kindle = data?.kindles.find(each => each.id === id);
  return kindle ? <EditKindleForm kindle={kindle} /> : null;
}

/** The form that changes the Kindle's name and address, then Remove. */
function EditKindleForm({kindle}: {kindle: Kindle}) {
  const {t} = useTranslation('core');
  const form = useAppForm(
    useEditKindleFormOptions(kindle, () => {
      // The sheet closes once it's saved
    }),
  );
  const removeRow = useRemoveRow(kindle);

  // The fields wrap the screen, as its sections must be the list's own children
  return (
    <form.AppForm>
      <form.Field name="name">
        {nameField => (
          <form.Field name="address">
            {addressField => (
              <form.EditScreen requiresChange>
                {() => (
                  <>
                    {/* TODO: Disable the fields while they save, as the other forms do, once iOS no
                        longer crashes when the sheet closes on a field that was just disabled with the
                        focus: https://github.com/expo/expo/issues/51674. A change made meanwhile is
                        dropped */}
                    <FieldGroup.Section title={t($ => $.core.kindles.name)}>
                      <TextInput
                        accessibilityLabel={t($ => $.core.kindles.name)}
                        defaultValue={nameField.value}
                        onChangeText={text => {
                          nameField.handleChange(text);
                        }}
                      />
                      <FieldGroup.SectionFooter>
                        <Feedback error={nameField.errors[0]?.message} />
                      </FieldGroup.SectionFooter>
                    </FieldGroup.Section>
                    <FieldGroup.Section title={t($ => $.core.kindles.address)}>
                      <TextInput
                        accessibilityLabel={t($ => $.core.kindles.address)}
                        defaultValue={addressField.value}
                        {...TEXT_FIELD_PROPS.email}
                        onChangeText={text => {
                          addressField.handleChange(text);
                        }}
                      />
                      <FieldGroup.SectionFooter>
                        <Feedback
                          error={addressField.errors[0]?.message ?? form.state.errors[0]?.message}
                        />
                      </FieldGroup.SectionFooter>
                    </FieldGroup.Section>
                    <FieldGroup.Section>{removeRow}</FieldGroup.Section>
                  </>
                )}
              </form.EditScreen>
            )}
          </form.Field>
        )}
      </form.Field>
    </form.AppForm>
  );
}

/**
 * Returns the row that removes the Kindle at once: the User can connect it again. A row rather than a
 * component, as Android's section only draws the rows it's given directly.
 */
function useRemoveRow(kindle: Kindle) {
  const {t} = useTranslation('core');
  const navigation = useNavigation();
  const destructive = useCSSVariable('--color-destructive');
  const removeKindle = useMutation(removeKindleMutation);
  const isRemoving = useRef(false);

  const remove = async () => {
    // A double tap removes it once
    if (isRemoving.current) {
      return;
    }
    isRemoving.current = true;

    // Back to Settings first, whose list the Kindle leaves once it's removed
    navigation.goBack();

    try {
      await removeKindle.mutateAsync(kindle.id);
    } catch {
      toast.error(t($ => $.core.errors.somethingWentWrong));
      return;
    }
    toast.success(t($ => $.core.kindles.removed));
  };

  return (
    <ListItem
      onPress={() => {
        void remove();
      }}
    >
      <Text textStyle={{color: String(destructive)}}>{t($ => $.core.kindles.remove)}</Text>
    </ListItem>
  );
}
