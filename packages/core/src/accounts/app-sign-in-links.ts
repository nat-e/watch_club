/**
 * App Sign-In Links: the web app creates one for the signed-in User, and the mobile app that opens it
 * asks who it signs in.
 */
import {mutationOptions} from '@tanstack/react-query';
import {checkAppSignInLink, createAppSignInLink} from '@watchclub/api';

/**
 * The mutation that creates the signed-in User's App Sign-In Link, which replaces their last one, and
 * returns the link's token.
 */
export const createAppSignInLinkMutation = mutationOptions({
  mutationFn: async () => {
    const {data} = await createAppSignInLink({throwOnError: true});
    return data.token;
  },
});

/**
 * Returns the username of the User that the App Sign-In Link with this token signs in, or null once the
 * link no longer works. It asks the Instance at this URL, which may not be the one the app is signed in
 * to, and doesn't use the link.
 */
export async function appSignInLinkUsername(
  instanceUrl: string,
  token: string,
): Promise<string | null> {
  const {data} = await checkAppSignInLink({
    baseUrl: instanceUrl,
    body: {token},
    throwOnError: true,
  });
  return data.username;
}
