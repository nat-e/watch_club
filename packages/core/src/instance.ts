/**
 * The Instance the app talks to: its name, which every User sees and the Instance Administrator
 * changes.
 */
import {mutationOptions, useSuspenseQuery} from '@tanstack/react-query';
import {getInstanceOptions, renameInstance} from '@watchclub/api';

/** The most characters an Instance Name has, which the server checks too. */
export const INSTANCE_NAME_MAX_LENGTH = 30;

/**
 * Returns the Instance Name, which texts such as "On {{name}}" show. Both apps load the Instance
 * before their screens show, so they don't wait for it.
 */
export function useInstanceName(): string {
  const {data: instance} = useSuspenseQuery(getInstanceOptions());
  return instance.name;
}

/**
 * Returns why the name, without the spaces around it, can't be the Instance Name, or null when it
 * can. Counts characters as the server does.
 */
export function checkInstanceName(name: string): 'empty' | 'too_long' | null {
  const trimmed = name.trim();
  if (trimmed === '') {
    return 'empty';
  }
  // In characters, rather than UTF-16 units
  return [...trimmed].length > INSTANCE_NAME_MAX_LENGTH ? 'too_long' : null;
}

/**
 * The mutation that changes the Instance Name, for the Instance Administrator only. It ends once the
 * Instance is reloaded, so that the app shows the new name.
 */
export const renameInstanceMutation = mutationOptions({
  mutationFn: async (name: string) => {
    await renameInstance({body: {name}, throwOnError: true});
  },
  onSuccess: async (_result, _name, _onMutateResult, {client}) => {
    await client.invalidateQueries({queryKey: getInstanceOptions().queryKey});
  },
});
