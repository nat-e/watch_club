import * as videojs from '@videojs/react';
import type {Marker} from '@watchclub/api';
import {useSkipButton} from '@watchclub/core/playback/markers';
import {
  type AutomaticNext,
  type NextCountdown,
  useNextCountdown,
} from '@watchclub/core/playback/next-countdown';
import * as icons from 'lucide-react';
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
  const positionSeconds = time?.currentTime ?? 0;
  // None until the video loads, when it can't move yet
  const durationSeconds = time?.duration ?? 0;
  const countdown = useNextCountdown(automaticNext, {
    markers,
    durationSeconds,
    positionSeconds,
    isHidden,
  });
  const skipButton = useSkipButton(markers, positionSeconds);

  return (
    <>
      <p role="status" className="sr-only">
        {countdown?.announcement}
      </p>
      <div
        // A tap on the video pauses it, but not one here
        data-interactive=""
        className="pointer-events-none absolute inset-x-group bottom-28 z-40 flex justify-end gap-related *:pointer-events-auto"
      >
        {countdown !== null ? (
          <CountdownButtons countdown={countdown} />
        ) : skipButton !== null && !isHidden && durationSeconds > 0 ? (
          <Button
            variant="secondary"
            onClick={() => {
              void time?.seek(skipButton.skipTo);
            }}
          >
            <icons.SkipForwardIcon />
            {skipButton.label}
          </Button>
        ) : null}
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
        <icons.SkipForwardIcon className="relative" />
        <span className="relative truncate">{countdown.label}</span>
      </Button>
      <Button variant="secondary" onClick={countdown.cancel}>
        {t($ => $.core.controls.cancel)}
      </Button>
    </>
  );
}
