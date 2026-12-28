import {Button} from '@expo/ui';
import {useMutation, useQuery} from '@tanstack/react-query';
import type {Kindle} from '@watchclub/api';
import {
  kindlesQuery,
  removeKindleMutation,
  useEditKindleFormOptions,
} from '@watchclub/core/kindles/kindles';
import {useLocalSearchParams, useNavigation} from 'expo-router';
import {useTranslation} from 'react-i18next';
import {toast} from 'sonner-native';
import {useAppForm} from '@/components/forms/form';
import {FormScreen} from '@/components/layouts/form-screen';

/** A Kindle of the User, to change or remove. It goes back to Settings after either. */
export default function EditKindle() {
  const {id} = useLocalSearchParams<{id: string}>();
  const {data} = useQuery(kindlesQuery);
  const kindle = data?.kindles.find(each => each.id === id);
  return kindle && <EditKindleForm kindle={kindle} />;
}

/** The form that changes the Kindle's name and address, then Remove, which removes it at once. */
function EditKindleForm({kindle}: {kindle: Kindle}) {
  const {t} = useTranslation('core');
  const navigation = useNavigation();
  const removeKindle = useMutation(removeKindleMutation);
  const form = useAppForm(
    useEditKindleFormOptions(kindle, () => {
      toast.success(t($ => $.core.kindles.saved));
      // Unless the User already left
      if (navigation.isFocused()) {
        navigation.goBack();
      }
    }),
  );

  const remove = async () => {
    // Back to Settings first, which the Kindle leaves once it's removed
    navigation.goBack();
    try {
      await removeKindle.mutateAsync(kindle.id);
      toast.success(t($ => $.core.kindles.removed));
    } catch {
      toast.error(t($ => $.core.errors.somethingWentWrong));
    }
  };

  return (
    <FormScreen>
      <form.Field name="name">
        {field => <field.TextField label={t($ => $.core.kindles.name)} purpose="text" />}
      </form.Field>
      <form.Field name="address">
        {field => <field.TextField label={t($ => $.core.kindles.address)} purpose="email" />}
      </form.Field>
      <form.AppForm>
        <form.SubmitButton>{t($ => $.core.settings.save)}</form.SubmitButton>
        <form.FormFeedback />
      </form.AppForm>
      <Button
        variant="text"
        label={t($ => $.core.kindles.remove)}
        onPress={() => {
          void remove();
        }}
      />
    </FormScreen>
  );
}
