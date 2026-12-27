import type {QueryClient} from '@tanstack/react-query';
import {type ParsedLocation, redirect} from '@tanstack/react-router';
import type {CurrentUser} from '@watchclub/api';
import {currentUserQuery} from '@watchclub/core/accounts/current-user';

/**
 * Returns the signed-in User, for the `beforeLoad` of the pages only Users see. Sends visitors to
 * sign in instead, then back to `location` afterwards.
 */
export async function requireSignIn(
  queryClient: QueryClient,
  location: ParsedLocation,
): Promise<CurrentUser> {
  const user = await queryClient.ensureQueryData(currentUserQuery);
  if (!user) {
    // biome-ignore lint/style/useNamingConvention: URL parameters are snake_case
    throw redirect({to: '/sign-in', search: {return_to: location.href}});
  }
  return user;
}
