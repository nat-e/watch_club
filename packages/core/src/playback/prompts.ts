/**
 * The Player's prompts: the buttons it offers at some moments of the video, whether its controls show
 * or not. Each app only draws the one to show.
 */
import {type SkipButton, useSkipButton} from './markers';
import {
  type AutomaticNext,
  type CountedVideo,
  type NextCountdown,
  useNextCountdown,
} from './next-countdown';

/** The prompt that the Player shows: the countdown to the next Media File, or a skip button. */
export type PlayerPrompt =
  | {kind: 'countdown'; countdown: NextCountdown}
  | {kind: 'skip'; skipButton: SkipButton};

/** The video as it plays, which decides the prompt. */
interface PromptedVideo extends CountedVideo {
  positionSeconds: number;
  /** Whether something else takes the prompts' place, such as the Thumbnail of the seek bar */
  isHidden: boolean;
}

/**
 * Returns the prompt to show at this position, or null, as before the video loads, when it can't move
 * yet. The countdown wins over skipping the Intro or the Recap. It moves on by itself once it's over.
 */
export function usePlayerPrompt(
  automaticNext: AutomaticNext,
  {isHidden, ...video}: PromptedVideo,
): PlayerPrompt | null {
  const canShow = !isHidden && video.durationSeconds > 0;
  const countdown = useNextCountdown(automaticNext, canShow ? video : null);
  const skipButton = useSkipButton(video.markers, video.positionSeconds);

  if (countdown !== null) {
    return {kind: 'countdown', countdown};
  }
  return canShow && skipButton !== null ? {kind: 'skip', skipButton} : null;
}
