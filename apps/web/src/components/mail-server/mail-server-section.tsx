import {useMutation} from '@tanstack/react-query';
import type {MailSecurity, MailServer} from '@watchclub/api';
import {
  type MailServerProblem,
  setUpMailServerMutation,
  turnOffMailServerMutation,
} from '@watchclub/core/mail-server/mail-server';
import {useState} from 'react';
import {useTranslation} from 'react-i18next';
import {toast} from 'sonner';
import {DeleteDialog} from '@/components/delete-dialog';
import {useAppForm} from '@/components/forms/form';
import {SelectField} from '@/components/forms/select-field';
import {SettingsSection} from '@/components/layouts/settings-section';
import {Button} from '@/components/ui/button';

/** The values of the form of the Mail Server. */
interface MailServerValues {
  senderAddress: string;
  host: string;
  port: string;
  security: MailSecurity;
  username: string;
  /** Blank to keep the saved one */
  password: string;
}

/** The values of the form while there's no Mail Server: the port is the one of TLS */
const EMPTY_VALUES: MailServerValues = {
  senderAddress: '',
  host: '',
  port: '465',
  security: 'tls',
  username: '',
  password: '',
};

function savedValues(mailServer: MailServer): MailServerValues {
  return {
    senderAddress: mailServer.sender_address,
    host: mailServer.host,
    port: String(mailServer.port),
    security: mailServer.security,
    username: mailServer.username ?? '',
    password: '',
  };
}

/**
 * The host's Mail Server in Instance settings, which sends Books to Kindles. The server signs in to it
 * before it saves it. `mailServer` is null until it's set up.
 */
export function MailServerSection({mailServer}: {mailServer: MailServer | null}) {
  const {t} = useTranslation(['web', 'core']);
  const setUp = useMutation(setUpMailServerMutation);
  const turnOff = useMutation(turnOffMailServerMutation);
  const [isTurningOff, setIsTurningOff] = useState(false);
  const hasSavedPassword = mailServer !== null && mailServer.username !== null;

  const problemError = (problem: MailServerProblem) => {
    switch (problem) {
      case 'sender_address_invalid':
        return {fields: {senderAddress: t($ => $.web.mailServer.senderAddressInvalid)}};
      case 'host_empty':
        return {fields: {host: t($ => $.web.mailServer.enterServer)}};
      case 'password_required':
        return {fields: {password: t($ => $.web.mailServer.enterPassword)}};
      case 'connection_failed':
        return t($ => $.web.mailServer.connectionFailed);
      case 'credentials_refused':
        return t($ => $.web.mailServer.credentialsRefused);
    }
  };

  const form = useAppForm({
    defaultValues: mailServer === null ? EMPTY_VALUES : savedValues(mailServer),
    validators: [
      {
        // On submit only, as the fields are empty at first
        triggers: [],
        run: ({value, createErrorMap}) => {
          const errors = createErrorMap();
          if (!isPort(value.port)) {
            errors.fields.port = t($ => $.web.mailServer.portInvalid);
          }
          // A password alone would be left out
          if (value.username.trim() === '' && value.password !== '') {
            errors.fields.username = t($ => $.web.mailServer.enterUsername);
          }
          return errors;
        },
      },
    ],
    onSubmit: async ({value, formApi, createValidationError}) => {
      const username = value.username.trim();
      let problem: MailServerProblem | null;
      try {
        // biome-ignore-start lint/style/useNamingConvention: the API's fields are snake_case
        problem = await setUp.mutateAsync({
          sender_address: value.senderAddress,
          host: value.host,
          port: Number(value.port),
          security: value.security,
          credentials:
            username === ''
              ? null
              : {username, password: value.password === '' ? undefined : value.password},
        });
        // biome-ignore-end lint/style/useNamingConvention: the API's fields are snake_case
      } catch {
        return createValidationError(t($ => $.core.errors.somethingWentWrong));
      }
      if (problem !== null) {
        return createValidationError(problemError(problem));
      }

      formApi.reset({...value, password: ''});
      toast.success(t($ => $.web.mailServer.saved));
      return null;
    },
  });

  return (
    <SettingsSection
      title={t($ => $.web.mailServer.title)}
      description={t($ => $.web.mailServer.description)}
    >
      <form.AppForm>
        <form.Form className="flex flex-col items-start gap-6 sm:max-w-sm">
          <form.Field name="senderAddress">
            {field => (
              <field.TextField
                label={t($ => $.web.mailServer.senderAddress)}
                hint={t($ => $.web.mailServer.senderAddressHint)}
                type="email"
                autoComplete="off"
              />
            )}
          </form.Field>
          <div className="grid w-full grid-cols-[1fr_6rem] gap-4">
            <form.Field name="host">
              {field => (
                <field.TextField label={t($ => $.web.mailServer.server)} autoComplete="off" />
              )}
            </form.Field>
            <form.Field name="port">
              {field => (
                <field.TextField
                  label={t($ => $.web.mailServer.port)}
                  inputMode="numeric"
                  autoComplete="off"
                />
              )}
            </form.Field>
          </div>
          <form.Field name="security">
            {field => (
              <SelectField<MailSecurity>
                label={t($ => $.web.mailServer.security)}
                options={[
                  {value: 'tls', label: t($ => $.web.mailServer.securities.tls)},
                  {value: 'starttls', label: t($ => $.web.mailServer.securities.starttls)},
                  {value: 'none', label: t($ => $.web.mailServer.securities.none)},
                ]}
                value={field.value}
                onChange={field.handleChange}
              />
            )}
          </form.Field>
          <form.Field name="username">
            {field => (
              <field.TextField
                label={t($ => $.web.mailServer.username)}
                hint={t($ => $.web.mailServer.usernameHint)}
                autoComplete="off"
              />
            )}
          </form.Field>
          <form.Field name="password">
            {field => (
              <field.TextField
                label={t($ => $.web.mailServer.password)}
                hint={
                  hasSavedPassword
                    ? t($ => $.web.mailServer.passwordKeepHint)
                    : t($ => $.web.mailServer.passwordHint)
                }
                type="password"
                // Keeps the browser from filling the User's own password in
                autoComplete="new-password"
              />
            )}
          </form.Field>
          <form.FormError />
          <div className="flex flex-wrap gap-2">
            <form.SubmitButton requiresChange pending={t($ => $.web.mailServer.saving)}>
              {t($ => $.web.mailServer.save)}
            </form.SubmitButton>
            {mailServer !== null && (
              <Button
                variant="ghost"
                onClick={() => {
                  setIsTurningOff(true);
                }}
              >
                {t($ => $.web.mailServer.turnOff)}
              </Button>
            )}
          </div>
        </form.Form>
      </form.AppForm>
      <DeleteDialog
        title={t($ => $.web.mailServer.turnOffTitle)}
        confirmLabel={t($ => $.web.mailServer.turnOff)}
        description={t($ => $.web.mailServer.turnOffDescription)}
        deletedMessage={t($ => $.web.mailServer.turnedOff)}
        onDelete={() => turnOff.mutateAsync()}
        open={isTurningOff}
        onOpenChange={setIsTurningOff}
      />
    </SettingsSection>
  );
}

/** Returns whether the text is a port's number, from 1 to 65535. */
function isPort(text: string): boolean {
  const port = Number(text);
  return Number.isInteger(port) && port >= 1 && port <= 65_535;
}
