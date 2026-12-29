// @vitest-environment jsdom
import type {Marker} from '@watchclub/api';
import {act, type ReactNode} from 'react';
import {createRoot, type Root} from 'react-dom/client';
import {I18nextProvider} from 'react-i18next';
import {afterEach, beforeEach, describe, expect, it, vi} from 'vitest';
import {createI18n} from '../../src/l10n';
import {
  type AutomaticNext,
  type Countdown,
  countdownAt,
  type NextCountdown,
  useAutomaticNext,
  useNextCountdown,
} from '../../src/playback/next-countdown';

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

const playNext = vi.fn<() => void>();
const handleMediaFileEnded = vi.fn<() => void>();
let automaticNext: AutomaticNext;
let prompt: NextCountdown | null;
let root: Root;

/** A Player that only runs the hooks, on a video of 4 minutes without Credits. */
function TestPlayer({
  positionSeconds,
  isPromptHidden = false,
}: {
  positionSeconds: number;
  isPromptHidden?: boolean;
}) {
  automaticNext = useAutomaticNext({
    next: {name: 'S01E07', play: playNext, missingEpisodeMessage: null},
    handleMediaFileEnded,
    handleTimeUpdate: () => undefined,
    savePosition: () => undefined,
  });
  prompt = useNextCountdown(
    automaticNext,
    isPromptHidden ? null : {...videoWith(), positionSeconds},
  );
  return null;
}

async function show(player: ReactNode) {
  await act(() => {
    root.render(<I18nextProvider i18n={createI18n('en-US')}>{player}</I18nextProvider>);
  });
}

/** Plays the video from one second to another. */
async function playVideo(from: number, to: number) {
  for (let second = from; second <= to; second++) {
    await show(<TestPlayer positionSeconds={second} />);
  }
}

describe('the countdown in the Player', () => {
  beforeEach(() => {
    vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
    playNext.mockClear();
    handleMediaFileEnded.mockClear();
    root = createRoot(document.createElement('div'));
  });

  afterEach(async () => {
    await act(() => {
      root.unmount();
    });
    vi.unstubAllGlobals();
  });

  it('plays the next Media File once it is over, and only once', async () => {
    await playVideo(234, 239);
    expect(prompt?.label).toBe('Play S01E07');
    expect(playNext).not.toHaveBeenCalled();

    // The Player still draws the end of the video until the next one loads
    await playVideo(240, 242);

    expect(playNext).toHaveBeenCalledOnce();
  });

  it('leaves once canceled, and the end of the video stays on the Media File', async () => {
    await playVideo(234, 237);

    await act(() => {
      prompt?.cancel();
    });
    expect(prompt).toBeNull();
    await playVideo(238, 240);

    expect(automaticNext.handleEnded()).toBe(true);
    expect(playNext).not.toHaveBeenCalled();
    expect(handleMediaFileEnded).not.toHaveBeenCalled();
  });

  it('moves on at the end of the video without a countdown', async () => {
    await show(<TestPlayer positionSeconds={240} isPromptHidden />);
    expect(prompt).toBeNull();

    expect(automaticNext.handleEnded()).toBe(false);
    expect(handleMediaFileEnded).toHaveBeenCalledOnce();
  });
});
