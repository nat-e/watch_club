import type {Marker} from '@watchclub/api';
import {describe, expect, it} from 'vitest';
import {type Countdown, countdownAt} from '../../src/playback/next-countdown';

function marker(kind: Marker['kind'], start: number, end: number): Marker {
  // biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
  return {kind, start_seconds: start, end_seconds: end};
}

/** Returns a video of 4 minutes with these Markers. */
function videoWith(...markers: Marker[]) {
  return {markers, durationSeconds: 240};
}

/** Returns the countdown once the video was at each of these positions, in order. */
function countdownAfter(
  positions: number[],
  video: {markers: Marker[]; durationSeconds: number},
): Countdown | null {
  return positions.reduce<Countdown | null>(
    (last, position) => countdownAt(last, position, video),
    null,
  );
}

describe('countdownAt', () => {
  const withCredits = videoWith(marker('credits', 220, 240));

  it('counts 5 seconds from the start of the Credits', () => {
    expect(countdownAfter([219, 219.9], withCredits)).toBeNull();
    expect(countdownAfter([219.9, 220], withCredits)).toMatchObject({startedAt: 220, progress: 0});
    expect(countdownAfter([220, 221.5, 222.5], withCredits)?.progress).toBe(0.5);
    expect(countdownAfter([220, 222, 224, 225], withCredits)?.progress).toBe(1);
    expect(countdownAfter([220, 222, 224, 225, 226], withCredits)?.progress).toBe(1);
  });

  it.each([
    {name: 'without Markers', video: videoWith()},
    {name: 'with Credits that start later', video: videoWith(marker('credits', 238, 240))},
    {
      name: 'with an Intro and a Recap',
      video: videoWith(marker('recap', 0, 40), marker('intro', 40, 60)),
    },
  ])('counts the last 5 seconds of a video $name', ({video}) => {
    expect(countdownAfter([50], video)).toBeNull();
    expect(countdownAfter([234, 234.9], video)).toBeNull();
    expect(countdownAfter([234.9, 235], video)).toMatchObject({startedAt: 235, progress: 0});
    expect(countdownAfter([235, 237, 239, 240], video)?.progress).toBe(1);
  });

  it('stays the same at the same position, as in a pause', () => {
    const countdown = countdownAfter([220, 221], withCredits);

    expect(countdownAt(countdown, 221, withCredits)).toBe(countdown);
  });

  it('goes on between positions a second apart, as the phone gives them', () => {
    expect(countdownAfter([220.4, 221.4, 222.4], withCredits)).toMatchObject({startedAt: 220.4});
  });

  it.each([
    {name: 'forward', to: 230},
    {name: 'back', to: 221},
  ])('starts again after a jump $name', ({to}) => {
    expect(countdownAfter([220, 222, 223, to], withCredits)).toEqual({
      startedAt: to,
      position: to,
      progress: 0,
    });
  });

  it('ends after a jump back before it', () => {
    expect(countdownAfter([220, 222, 223, 200], withCredits)).toBeNull();
  });

  it('fills up by the end after a jump into the last seconds', () => {
    expect(countdownAfter([220, 238, 239], withCredits)?.progress).toBe(0.5);
    expect(countdownAfter([220, 238, 239, 240], withCredits)?.progress).toBe(1);
  });

  it.each([0, Number.NaN])('is nothing while the duration is %d', durationSeconds => {
    expect(countdownAt(null, 0, {markers: withCredits.markers, durationSeconds})).toBeNull();
    expect(countdownAt(null, 230, {markers: withCredits.markers, durationSeconds})).toBeNull();
  });

  it('counts from the beginning of a video of under 5 seconds', () => {
    const video = {markers: [], durationSeconds: 4};

    expect(countdownAfter([0], video)).toMatchObject({startedAt: 0, progress: 0});
    expect(countdownAfter([0, 2], video)?.progress).toBe(0.5);
  });

  it.each([240, 241])('is over at the end of the video, even from a jump to %d', position => {
    expect(countdownAt(null, position, withCredits)).toEqual({
      startedAt: 240,
      position: 240,
      progress: 1,
    });
  });
});
