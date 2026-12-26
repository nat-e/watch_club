/**
 * The poster a tap reveals: where the User can't hover, the first tap on a Content's poster shows
 * what hovering does, its title, its details and its Play or Request button, and the next one opens
 * the Content or does the action. Each app draws it, and hides it once the User taps elsewhere or
 * scrolls away.
 */
import {useCallback, useEffect, useState} from 'react';

/** Hides the poster that a tap revealed, or null while there's none: only one shows at a time. */
let hideRevealed: (() => void) | null = null;

/** Whether a tap revealed a poster, and what reveals it. */
export interface PosterReveal {
  isRevealed: boolean;
  /** Reveals it, and hides the poster that a tap revealed before */
  reveal: () => void;
}

/** Returns whether a tap revealed this poster, which `hideRevealedPoster` or another poster undoes. */
export function usePosterReveal(): PosterReveal {
  const [isRevealed, setIsRevealed] = useState(false);
  const hide = useCallback(() => {
    setIsRevealed(false);
  }, []);

  // A poster that leaves the screen while revealed leaves nothing to hide behind
  useEffect(
    () => () => {
      if (hideRevealed === hide) {
        hideRevealed = null;
      }
    },
    [hide],
  );

  return {
    isRevealed,
    reveal: () => {
      hideRevealedPoster();
      hideRevealed = hide;
      setIsRevealed(true);
    },
  };
}

/** Hides the poster that a tap revealed, if any, as when the User taps elsewhere. */
export function hideRevealedPoster(): void {
  hideRevealed?.();
  hideRevealed = null;
}
