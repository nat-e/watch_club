/**
 * The User's Kindles, which WatchClub emails Books to: Amazon gives each one an email address, and
 * only takes files from the senders that the User approved there. The User connects them in Settings,
 * or in the pop-up of Read.
 */
import {formOptions} from '@tanstack/react-form';
import {mutationOptions, queryOptions, useMutation} from '@tanstack/react-query';
import * as api from '@watchclub/api';
import {useTranslation} from 'react-i18next';

/** The most characters a Kindle's name has, which the server checks too */
const KINDLE_NAME_MAX_LENGTH = 30;

/**
 * The query of the User's Kindles, oldest first, and of the Sender Address, which is null while the
 * Instance has no Mail Server: nothing can be sent then.
 */
export const kindlesQuery = queryOptions(api.listKindlesOptions());

/** The Amazon stores that have Kindles, by the region they're for. The others use amazon.com */
const AMAZON_STORES_BY_REGION = new Map([
  ['AU', 'amazon.com.au'],
  ['BR', 'amazon.com.br'],
  ['CA', 'amazon.ca'],
  ['DE', 'amazon.de'],
  ['ES', 'amazon.es'],
  ['FR', 'amazon.fr'],
  ['GB', 'amazon.co.uk'],
  ['IN', 'amazon.in'],
  ['IT', 'amazon.it'],
  ['JP', 'amazon.co.jp'],
  ['MX', 'amazon.com.mx'],
  ['NL', 'amazon.nl'],
]);

/** The Amazon store that a User's Kindles are likely registered to. */
export interface AmazonStore {
  /** Such as "amazon.fr" */
  name: string;
  /** The page with both the addresses of the User's Kindles and the senders they approved */
  kindleSettingsUrl: string;
}

/** Returns the Amazon store of a region, such as `FR`, or amazon.com when it's unknown. */
export function amazonStore(region: string | null): AmazonStore {
  const name = AMAZON_STORES_BY_REGION.get(region ?? '') ?? 'amazon.com';
  return {name, kindleSettingsUrl: `https://www.${name}/hz/mycd/myx#/home/settings/pdoc`};
}

/** The values of the form of a Kindle. */
interface KindleValues {
  address: string;
  name: string;
}

/**
 * Returns the options of the form that connects a Kindle, for each app's `useAppForm`: its address,
 * and its name, which can stay blank. Once it's connected, which reloads the User's Kindles,
 * `onConnected` gets it.
 */
export function useConnectKindleFormOptions(onConnected: (kindle: api.Kindle) => void) {
  const validationErrorOf = useKindleValidationError();
  const connect = useMutation(connectKindleMutation);
  const defaultValues: KindleValues = {address: '', name: ''};
  return formOptions({
    defaultValues,
    onSubmit: async ({value, createValidationError}) => {
      let kindle: api.Kindle;
      try {
        kindle = await connect.mutateAsync({
          address: value.address,
          name: value.name.trim() === '' ? null : value.name,
        });
      } catch (error) {
        return createValidationError(validationErrorOf(error));
      }
      onConnected(kindle);
      return null;
    },
  });
}

/** The mutation that connects a Kindle, then reloads the User's Kindles. */
const connectKindleMutation = mutationOptions({
  mutationFn: async (newKindle: api.NewKindle) => {
    const {data} = await api.connectKindle({body: newKindle, throwOnError: true});
    return data;
  },
  onSuccess: async (_kindle, _newKindle, _onMutateResult, {client}) => {
    await client.invalidateQueries({queryKey: kindlesQuery.queryKey});
  },
});

/**
 * Returns the options of the form that changes a Kindle's address and name, for each app's
 * `useAppForm`. Once they're saved, which reloads the User's Kindles, `onSaved` runs.
 */
export function useEditKindleFormOptions(kindle: api.Kindle, onSaved: () => void) {
  const validationErrorOf = useKindleValidationError();
  const update = useMutation(updateKindleMutation);
  const defaultValues: KindleValues = {address: kindle.address, name: kindle.name};
  return formOptions({
    defaultValues,
    onSubmit: async ({value, createValidationError}) => {
      try {
        await update.mutateAsync({id: kindle.id, ...value});
      } catch (error) {
        return createValidationError(validationErrorOf(error));
      }
      onSaved();
      return null;
    },
  });
}

/** The mutation that changes a Kindle's address and name, then reloads the User's Kindles. */
const updateKindleMutation = mutationOptions({
  mutationFn: async ({id, address, name}: api.KindleUpdate & {id: api.KindleId}) => {
    await api.updateKindle({path: {id}, body: {address, name}, throwOnError: true});
  },
  onSuccess: async (_result, _variables, _onMutateResult, {client}) => {
    await client.invalidateQueries({queryKey: kindlesQuery.queryKey});
  },
});

/**
 * The mutation that removes a Kindle, then reloads the User's Kindles, also when it fails, as the
 * Kindle may be gone already.
 */
export const removeKindleMutation = mutationOptions({
  mutationFn: async (id: api.KindleId) => {
    await api.removeKindle({path: {id}, throwOnError: true});
  },
  onSettled: async (_result, _error, _id, _onMutateResult, {client}) => {
    await client.invalidateQueries({queryKey: kindlesQuery.queryKey});
  },
});

/** Returns the function that turns a failure to save a Kindle into the form's error. */
function useKindleValidationError() {
  const {t} = useTranslation('core');
  return (error: unknown): string | {fields: Partial<KindleValues>} => {
    if (api.hasCode(error, 'address_invalid')) {
      return {fields: {address: t($ => $.core.kindles.addressInvalid)}};
    }
    if (api.hasCode(error, 'already_connected')) {
      return {fields: {address: t($ => $.core.kindles.alreadyConnected)}};
    }
    if (api.hasCode(error, 'name_empty')) {
      return {fields: {name: t($ => $.core.kindles.nameEmpty)}};
    }
    if (api.hasCode(error, 'name_too_long')) {
      return {fields: {name: t($ => $.core.kindles.nameTooLong, {max: KINDLE_NAME_MAX_LENGTH})}};
    }
    return t($ => $.core.errors.somethingWentWrong);
  };
}
