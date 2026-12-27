import {useMutation} from '@tanstack/react-query';
import {createFileRoute} from '@tanstack/react-router';
import {
  checkInstanceName,
  INSTANCE_NAME_MAX_LENGTH,
  type InstanceNameProblem,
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
  const problemMessage = (problem: InstanceNameProblem): string => {
    switch (problem) {
      case 'empty':
        return t($ => $.web.instanceSettings.nameEmpty);
      case 'too_long':
        return t($ => $.web.instanceSettings.nameTooLong, {max: INSTANCE_NAME_MAX_LENGTH});
    }
  };
  const form = useAppForm({
    defaultValues: {name: instanceName},
    validators: [
      {
        // On submit only, as the name is empty while the Instance Administrator types another
        triggers: [],
        run: ({value, createErrorMap}) => {
          const errors = createErrorMap();
          const problem = checkInstanceName(value.name);
          if (problem !== null) {
            errors.fields.name = problemMessage(problem);
          }
          return errors;
        },
      },
    ],
    onSubmit: async ({value, formApi, createValidationError}) => {
      const name = value.name.trim();
      let problem: InstanceNameProblem | null;
      try {
        problem = await rename.mutateAsync(name);
      } catch {
        return createValidationError(t($ => $.core.errors.somethingWentWrong));
      }
      if (problem !== null) {
        return createValidationError({fields: {name: problemMessage(problem)}});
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
              <field.TextField label={t($ => $.web.instanceSettings.name)} autoComplete="off" />
            )}
          </form.Field>
          <form.FormError />
          <form.SubmitButton className="w-full sm:w-auto" requiresChange>
            {t($ => $.web.instanceSettings.save)}
          </form.SubmitButton>
        </form.Form>
      </form.AppForm>
    </SettingsSection>
  );
}
