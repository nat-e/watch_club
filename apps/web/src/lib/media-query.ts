import {useCallback, useSyncExternalStore} from 'react';

/**
 * Returns whether the window matches the media query, such as `(width >= 64rem)`, and follows it as
 * the window changes.
 *
 * It's right from the first render, and changes before the browser paints the new size, so a layout
 * that depends on it never shows the wrong one first.
 */
export function useMediaQuery(query: string): boolean {
  const subscribe = useCallback(
    (onChange: () => void) => {
      const mediaQueryList = window.matchMedia(query);
      mediaQueryList.addEventListener('change', onChange);
      return () => {
        mediaQueryList.removeEventListener('change', onChange);
      };
    },
    [query],
  );
  return useSyncExternalStore(subscribe, () => window.matchMedia(query).matches);
}
