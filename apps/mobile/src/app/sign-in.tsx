import {useSignInFormOptions} from '@watchclub/core/accounts/sign-in';
import {Stack, useLocalSearchParams} from 'expo-router';
import {useRef} from 'react';
import {useTranslation} from 'react-i18next';
import {useAppForm} from '@/components/forms/form';
import type {FocusableField} from '@/components/forms/text-field';
import {FormScreen} from '@/components/layouts/form-screen';
import {checkInstance, type InstanceError} from '@/instance-url';
import {useSession, useSessionStore} from '@/session';

/**
 * The screen that signs the User in to their WatchClub. An App Sign-In Link that no longer works opens it
 * with the link's address.
 */
export default function SignIn() {
  const {session} = useSession();
  const params = useLocalSearchParams();
  // An array when a link repeats the parameter
  const address = typeof params.address === 'string' ? params.address : session.instanceUrl;
  // Another form for another address, as a form's fields only start with it
  return <SignInForm key={address} address={address} />;
}

/**
 * The form with the address of the User's WatchClub, which starts with `address`, their username and
 * their password.
 */
function SignInForm({address}: {address: string | null}) {
  const {t} = useTranslation(['mobile', 'core']);
  const sessionStore = useSessionStore();
  // The keyboard's next key moves from one field to the next
  const usernameInput = useRef<FocusableField>(null);
  const passwordInput = useRef<FocusableField>(null);
  // The URL the credentials go to, which the address form's submission found a WatchClub at
  const destination = useRef<string | null>(null);
  const signInForm = useAppForm(
    useSignInFormOptions(credentials => {
      if (destination.current === null) {
        throw new Error('the credentials only go where the address form found a WatchClub');
      }
      return sessionStore.signIn(destination.current, credentials);
    }),
  );
  // The address first, so the credentials only go where a check found a WatchClub
  const instanceForm = useInstanceForm(address, async instanceUrl => {
    destination.current = instanceUrl;
    await signInForm.handleSubmit();
  });

  return (
    <>
      <Stack.Screen options={{headerShown: true, title: t($ => $.core.signIn.title)}} />
      <FormScreen description={address === null ? t($ => $.mobile.signIn.description) : undefined}>
        <instanceForm.Field name="address">
          {field => (
            <field.TextField
              label={t($ => $.mobile.signIn.address)}
              purpose="url"
              placeholder={t($ => $.mobile.signIn.addressPlaceholder)}
              autoFocus={address === null}
              returnKeyType="next"
              onSubmitEditing={() => {
                usernameInput.current?.focus();
              }}
            />
          )}
        </instanceForm.Field>
        <signInForm.Field name="username">
          {field => (
            <field.TextField
              ref={usernameInput}
              label={t($ => $.core.user.username)}
              purpose="username"
              autoFocus={address !== null}
              returnKeyType="next"
              onSubmitEditing={() => {
                passwordInput.current?.focus();
              }}
            />
          )}
        </signInForm.Field>
        <signInForm.Field name="password">
          {field => (
            <field.TextField
              ref={passwordInput}
              label={t($ => $.core.user.password)}
              purpose="current-password"
              returnKeyType="go"
              onSubmitEditing={() => {
                void instanceForm.handleSubmit();
              }}
            />
          )}
        </signInForm.Field>
        <instanceForm.AppForm>
          <instanceForm.SubmitButton>{t($ => $.core.signIn.submit)}</instanceForm.SubmitButton>
        </instanceForm.AppForm>
        <signInForm.AppForm>
          <signInForm.FormFeedback hint={t($ => $.core.signIn.forgotPassword)} />
        </signInForm.AppForm>
      </FormScreen>
    </>
  );
}

/**
 * Returns the form with the Instance's address, which starts with `initialAddress`. It checks
 * that a WatchClub that's set up answers there once the User leaves the field, and on submit, which
 * then gives the Instance's URL to `signIn`.
 */
function useInstanceForm(
  initialAddress: string | null,
  signIn: (instanceUrl: string) => Promise<void>,
) {
  const {t} = useTranslation('mobile');
  const messages: Record<InstanceError, string> = {
    invalidAddress: t($ => $.mobile.signIn.enterAddress),
    unreachable: t($ => $.mobile.signIn.unreachable),
    needsSetup: t($ => $.mobile.signIn.needsSetup),
  };
  return useAppForm({
    defaultValues: {address: initialAddress ?? ''},
    validators: [
      {
        triggers: ['blur'],
        run: async ({value, createErrorMap, createOutput}) => {
          const check = await checkInstance(value.address);
          if ('url' in check) {
            return createOutput(check.url);
          }
          const errors = createErrorMap();
          errors.fields.address = messages[check.error];
          return errors;
        },
      },
    ],
    // The URL from this submission's check, which an earlier check can't replace
    onSubmit: ({validatorOutputs}) => {
      const [instanceUrl] = validatorOutputs;
      if (instanceUrl === undefined) {
        throw new Error('the address check runs on each submit, and gives the URL once it passes');
      }
      return signIn(instanceUrl);
    },
  });
}
