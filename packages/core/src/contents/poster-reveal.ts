/**
 * The poster a tap reveals: where the User can't hover, the first tap on a Content's poster shows
 * what hovering does, its title, its details and its Play or Request button, and the next one opens
 * the Content or does the action. Each app draws it, and hides it once the User taps elsewhere or
 * scrolls away.
 */
import {useCallback, useEffect, useState} from 'react';

/** Shows or hides the poster that a tap revealed, or null while there's none: only one shows at a time. */
let setRevealedPoster: ((isRevealed: boolean) => void) | null = null;

/** The state of a poster that a tap reveals. */
export interface PosterReveal {
  isRevealed: boolean;
  /** Reveals it, and hides the poster that a tap revealed before */
  reveal: () => void;
  /** Hides it, and leaves any other revealed poster. Stays the same function between renders */
  hide: () => void;
}

/** Returns whether a tap revealed this poster, and what reveals and hides it. */
export function usePosterReveal(): PosterReveal {
  const [isRevealed, setIsRevealed] = useState(false);

  const hide = useCallback(() => {
    // The setter is the poster's own, so it tells which poster is revealed
    if (setRevealedPoster === setIsRevealed) {
      hideRevealedPoster();
    }
  }, []);

  // A poster that leaves the screen while revealed leaves nothing to hide behind
  useEffect(() => hide, [hide]);

  return {
    isRevealed,
    reveal: () => {
      hideRevealedPoster();
      setRevealedPoster = setIsRevealed;
      setIsRevealed(true);
    },
    hide,
  };
}

/** Hides the poster that a tap revealed, if any, as when the User taps elsewhere. */
export function hideRevealedPoster(): void {
  setRevealedPoster?.(false);
  setRevealedPoster = null;
}
