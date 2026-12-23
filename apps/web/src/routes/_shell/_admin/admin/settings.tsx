import {useMutation} from '@tanstack/react-query';
import {createFileRoute} from '@tanstack/react-router';
import {hasCode} from '@watchclub/api';
import {
  checkInstanceName,
  INSTANCE_NAME_MAX_LENGTH,
  renameInstanceMutation,
  useInstanceName,
} from '@watchclub/core/instance';
import {useTranslation} from 'react-i18next';
import {toast} from 'sonner';
import {useAppForm} from '@/components/forms/form';
import {Page} from '@/components/layouts/page';
import {SettingsSection} from '@/components/layouts/settings-section';

/** Instance settings, where the Instance Administrator changes the Instance Name. */
export const Route = createFileRoute('/_shell/_admin/admin/settings')({
  component: InstanceSettings,
});

function InstanceSettings() {
  const {t} = useTranslation('web');
  return (
    <Page title={t($ => $.web.instanceSettings.title)}>
      <p className="max-w-readable leading-7 text-muted-foreground">
        {t($ => $.web.instanceSettings.description)}
      </p>
      <GeneralSection />
    </Page>
  );
}

/** The Instance Name, which the whole app shows once saved. */
function GeneralSection() {
  const {t} = useTranslation(['web', 'core']);
  const instanceName = useInstanceName();
  const rename = useMutation(renameInstanceMutation);
  const nameEmpty = t($ => $.web.instanceSettings.nameEmpty);
  const nameTooLong = t($ => $.web.instanceSettings.nameTooLong, {max: INSTANCE_NAME_MAX_LENGTH});
  const form = useAppForm({
    defaultValues: {name: instanceName},
    validators: [
      {
        // On submit only, as the name is empty while the Instance Administrator types another
        triggers: [],
        run: ({value, createErrorMap}) => {
          const errors = createErrorMap();
          switch (checkInstanceName(value.name)) {
            case 'empty':
              errors.fields.name = nameEmpty;
              break;
            case 'too_long':
              errors.fields.name = nameTooLong;
              break;
            case null:
              break;
          }
          return errors;
        },
      },
    ],
    onSubmit: async ({value, formApi, createValidationError}) => {
      const name = value.name.trim();
      try {
        await rename.mutateAsync(name);
      } catch (error) {
        if (hasCode(error, 'name_empty')) {
          return createValidationError({fields: {name: nameEmpty}});
        }
        if (hasCode(error, 'name_too_long')) {
          return createValidationError({fields: {name: nameTooLong}});
        }
        return createValidationError(t($ => $.core.errors.somethingWentWrong));
      }
      // Shows the name as saved, without the spaces around it
      formApi.reset({name});
      toast.success(t($ => $.web.instanceSettings.saved));
      return null;
    },
  });

  return (
    <SettingsSection
      title={t($ => $.web.instanceSettings.general)}
      description={t($ => $.web.instanceSettings.generalDescription)}
    >
      <form.AppForm>
        <form.Form className="flex flex-col items-start gap-6 sm:max-w-sm">
          <form.Field name="name">
            {field => (
              <field.TextField
                label={t($ => $.web.instanceSettings.name)}
                type="text"
                autoComplete="off"
              />
            )}
          </form.Field>
          <form.FormError />
          <form.SubmitButton className="w-full sm:w-auto">
            {t($ => $.core.settings.save)}
          </form.SubmitButton>
        </form.Form>
      </form.AppForm>
    </SettingsSection>
  );
}
