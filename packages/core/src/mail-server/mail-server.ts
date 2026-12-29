/**
 * The host's Mail Server, which WatchClub sends Books to Kindles through. Only the Instance
 * Administrator sees it, sets it up and turns it off.
 */
import {mutationOptions, type QueryClient, queryOptions} from '@tanstack/react-query';
import * as api from '@watchclub/api';
import {kindlesQuery} from '../kindles/kindles';

/** The query of the Mail Server's settings, without its password, or null until it's set up. */
export const mailServerQuery = queryOptions(api.getMailServerOptions());

/** The codes of the API's refusals of the Mail Server's settings */
const MAIL_SERVER_PROBLEMS = [
  'sender_address_invalid',
  'host_empty',
  'password_required',
  'connection_failed',
  'credentials_refused',
] as const;

/** The reason the Mail Server's settings weren't saved. */
export type MailServerProblem = (typeof MAIL_SERVER_PROBLEMS)[number];

/**
 * The mutation that saves the Mail Server's settings, once the server could sign in with them. It
 * resolves to the API's problem with the settings, or null once they're saved, and fails otherwise.
 */
export const setUpMailServerMutation = mutationOptions({
  mutationFn: async (settings: api.MailServerSettings): Promise<MailServerProblem | null> => {
    const {error} = await api.setUpMailServer({body: settings});
    if (error === undefined) {
      return null;
    }
    const problem = MAIL_SERVER_PROBLEMS.find(code => api.hasCode(error, code));
    if (problem === undefined) {
      throw error;
    }
    return problem;
  },
  onSuccess: async (problem, _settings, _onMutateResult, {client}) => {
    if (problem === null) {
      await reloadMailServer(client);
    }
  },
});

/** The mutation that turns the Mail Server off, which forgets its settings. The Kindles stay. */
export const turnOffMailServerMutation = mutationOptions({
  mutationFn: async () => {
    await api.turnOffMailServer({throwOnError: true});
  },
  onSuccess: async (_result, _variables, _onMutateResult, {client}) => {
    await reloadMailServer(client);
  },
});

/** Reloads the Mail Server, and the Kindles, which can receive Books only while there's one. */
async function reloadMailServer(client: QueryClient): Promise<void> {
  await Promise.all([
    client.invalidateQueries({queryKey: mailServerQuery.queryKey}),
    client.invalidateQueries({queryKey: kindlesQuery.queryKey}),
  ]);
}
