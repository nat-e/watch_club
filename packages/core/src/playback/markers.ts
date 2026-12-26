/**
 * The Markers of the video playing: its Intro, its Recap and its Credits, which the server finds. The
 * Player offers to skip an Intro and a Recap.
 */
import type {Marker} from '@watchclub/api';
import {useTranslation} from 'react-i18next';

/**
 * The last seconds of a Marker, when there's nothing left to skip. A jump can land just before the
 * second it asked for, which would offer to skip again.
 */
const TOO_LATE_SECONDS = 1;

/** The button that skips the Intro or the Recap playing. */
export interface SkipButton {
  /** "Skip intro" or "Skip recap" */
  label: string;
  /** The second it moves the video to: the Marker's end */
  skipTo: number;
}

/**
 * Returns the Intro or the Recap to offer to skip at this position, or null. Of two that overlap, it's
 * the first one: the other is next, if it still plays.
 */
export function skipMarkerAt(markers: Marker[], positionSeconds: number): Marker | null {
  const marker = markers.find(
    ({kind, start_seconds: start, end_seconds: end}) =>
      kind !== 'credits' && positionSeconds >= start && positionSeconds < end - TOO_LATE_SECONDS,
  );
  return marker ?? null;
}

/** Returns the button to show at this position, or null. */
export function useSkipButton(markers: Marker[], positionSeconds: number): SkipButton | null {
  const {t} = useTranslation('core');
  const marker = skipMarkerAt(markers, positionSeconds);
  if (marker === null) {
    return null;
  }
  return {
    label:
      marker.kind === 'recap' ? t($ => $.core.player.skipRecap) : t($ => $.core.player.skipIntro),
    skipTo: marker.end_seconds,
  };
}
