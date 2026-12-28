import {router} from 'expo-router';

/** Leaves the screen for the one under it, or for Home when a link opened it alone. */
export function goBackOrHome(): void {
  if (router.canGoBack()) {
    router.back();
  } else {
    router.replace('/');
  }
}

/** Goes to Home and closes every other screen, such as those of a session that just ended. */
export function goToHome(): void {
  if (router.canDismiss()) {
    router.dismissAll();
  }
  router.replace('/');
}

/**
 * Returns the name of the route below this one in a stack, which it's over or is about to open over,
 * or undefined for the stack's first screen.
 */
export function routeNameBelow(
  {routes}: {routes: Array<{key: string; name: string}>},
  route: {key?: string},
): string | undefined {
  // The first time a screen draws, the navigator doesn't list it yet: it opens over the last one
  const index = routes.findIndex(({key}) => key === route.key);
  const routeBelow = index === -1 ? routes.at(-1) : routes[index - 1];
  return routeBelow?.name;
}
