import {useMediaQuery} from '@/hooks/use-media-query';

/** Returns whether the window is as narrow as a phone's: under Tailwind's `md`. */
export function useIsMobile(): boolean {
  return useMediaQuery('(width < 48rem)');
}
