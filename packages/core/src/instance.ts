/**
 * The Instance the app talks to: its address, and its name, which every User sees and the Instance
 * Administrator changes.
 */
import {mutationOptions, useSuspenseQuery} from '@tanstack/react-query';
import {client, getInstanceOptions, hasCode, renameInstance} from '@watchclub/api';

/** The most characters an Instance Name has, which the server checks too. */
export const INSTANCE_NAME_MAX_LENGTH = 30;

/** Returns the address of the Instance that the app is signed in to now: in the web app, its own. */
export function currentInstanceUrl(): string {
  return client.getConfig().baseUrl ?? window.location.origin;
}

/**
 * Returns the Instance Name, which texts such as "On {{name}}" show. Both apps load the Instance
 * before their screens show, so they don't wait for it.
 */
export function useInstanceName(): string {
  const {data: instance} = useSuspenseQuery(getInstanceOptions());
  return instance.name;
}

/** The reason a name can't be the Instance Name. */
export type InstanceNameProblem = 'empty' | 'too_long';

/**
 * Returns why the name, without the spaces around it, can't be the Instance Name, or null when it
 * can. Counts characters as the server does.
 */
export function checkInstanceName(name: string): InstanceNameProblem | null {
  const trimmed = name.trim();
  if (trimmed === '') {
    return 'empty';
  }
  // In characters, rather than UTF-16 units
  return [...trimmed].length > INSTANCE_NAME_MAX_LENGTH ? 'too_long' : null;
}

/**
 * The mutation that changes the Instance Name, for the Instance Administrator only. It resolves to
 * the API's problem with the name, or null once the name changed and the Instance is reloaded, so
 * that the app shows the new name. It fails otherwise.
 */
export const renameInstanceMutation = mutationOptions({
  mutationFn: async (name: string): Promise<InstanceNameProblem | null> => {
    const {error} = await renameInstance({body: {name}});
    if (hasCode(error, 'name_empty')) {
      return 'empty';
    }
    if (hasCode(error, 'name_too_long')) {
      return 'too_long';
    }
    if (error !== undefined) {
      throw error;
    }
    return null;
  },
  onSuccess: async (problem, _name, _onMutateResult, {client}) => {
    if (problem === null) {
      await client.invalidateQueries({queryKey: getInstanceOptions().queryKey});
    }
  },
});
