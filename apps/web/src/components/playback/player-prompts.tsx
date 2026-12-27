import * as videojs from '@videojs/react';
import type {Marker} from '@watchclub/api';
import type {AutomaticNext, NextCountdown} from '@watchclub/core/playback/next-countdown';
import {usePlayerPrompt} from '@watchclub/core/playback/prompts';
import {SkipForwardIcon} from 'lucide-react';
import {useTranslation} from 'react-i18next';
import {Button} from '@/components/ui/button';

/**
 * The buttons that the Player offers at some moments of the video, whether the controls show or not:
 * the countdown to the next Media File, else the one that skips the Intro or the Recap. It stays
 * there while they're hidden, as screen readers only read a status that was there before its text.
 */
export function PlayerPrompts({
  markers,
  automaticNext,
  isHidden,
}: {
  markers: Marker[];
  automaticNext: AutomaticNext;
  /** Whether something else takes their place, such as the Thumbnail of the seek bar */
  isHidden: boolean;
}) {
  const time = videojs.usePlayer(videojs.selectTime);
  const prompt = usePlayerPrompt(automaticNext, {
    markers,
    durationSeconds: time?.duration ?? 0,
    positionSeconds: time?.currentTime ?? 0,
    isHidden,
  });

  return (
    <>
      <p role="status" className="sr-only">
        {prompt?.kind === 'countdown' && prompt.countdown.announcement}
      </p>
      <div
        // A tap on the video pauses it, but not one here
        data-interactive=""
        className="pointer-events-none absolute inset-x-group bottom-28 z-40 flex justify-end gap-related *:pointer-events-auto"
      >
        {prompt?.kind === 'countdown' && <CountdownButtons countdown={prompt.countdown} />}
        {prompt?.kind === 'skip' && (
          <Button
            variant="secondary"
            onClick={() => {
              void time?.seek(prompt.skipButton.skipTo);
            }}
          >
            <SkipForwardIcon />
            {prompt.skipButton.label}
          </Button>
        )}
      </div>
    </>
  );
}

/** The button that plays the next Media File, which fills up until the Player does, and Cancel. */
function CountdownButtons({countdown}: {countdown: NextCountdown}) {
  const {t} = useTranslation('core');

  return (
    <>
      <Button
        variant="secondary"
        onClick={countdown.play}
        className="relative min-w-0 shrink overflow-hidden"
      >
        <span
          aria-hidden="true"
          className="absolute inset-0 origin-left bg-white/20"
          style={{transform: `scaleX(${countdown.progress})`}}
        />
        <SkipForwardIcon className="relative" />
        <span className="relative truncate">{countdown.label}</span>
      </Button>
      <Button variant="secondary" onClick={countdown.cancel}>
        {t($ => $.core.controls.cancel)}
      </Button>
    </>
  );
}
