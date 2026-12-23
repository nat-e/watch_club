import {router} from 'expo-router';

/** Leaves the screen for the one under it, or for Home when a link opened it alone. */
export function goBackOrHome(): void {
  if (router.canGoBack()) {
    router.back();
  } else {
    router.replace('/');
  }
}
