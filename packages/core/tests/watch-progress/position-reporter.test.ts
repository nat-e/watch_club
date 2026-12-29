import {client, type Marker, type ScreenPosition} from '@watchclub/api';
import {afterEach, beforeEach, describe, expect, it, vi} from 'vitest';
import {
  createPositionReporter,
  type PositionReporter,
} from '../../src/watch-progress/position-reporter';

const INSTANCE = 'https://watchclub.example.com';

/** The positions the API received, in order */
let received: number[];

/** The URL of each request, in order */
let requestedUrls: string[];

/** Answers a report. Tests replace it to fail, or to take their time */
let answer: () => Promise<Response>;

/** Hears that the User plays on another Screen */
const handlePlayingElsewhere = vi.fn<() => void>();

beforeEach(() => {
  client.setConfig({baseUrl: INSTANCE});
  received = [];
  requestedUrls = [];
  handlePlayingElsewhere.mockClear();
  answer = async () => new Response(null, {status: 204});
  vi.stubGlobal('fetch', async (request: Request) => {
    const body: ScreenPosition = await request.json();
    received.push(body.position_seconds);
    requestedUrls.push(request.url);
    return await answer();
  });
});

afterEach(() => {
  vi.unstubAllGlobals();
});

/** Returns the reporter of a video that starts at this second, and its Credits at the other. */
function reporterFrom(startAt: number, creditsStart?: number): PositionReporter {
  const credits = (start: number): Marker => ({
    kind: 'credits',
    // biome-ignore-start lint/style/useNamingConvention: the API's fields are snake_case
    start_seconds: start,
    end_seconds: start + 60,
    // biome-ignore-end lint/style/useNamingConvention: the API's fields are snake_case
  });
  return createPositionReporter(
    {
      screenToken: 'screen-token',
      mediaFileId: 'file',
      startAt,
      markers: creditsStart === undefined ? [] : [credits(creditsStart)],
      keepalive: true,
    },
    handlePlayingElsewhere,
  );
}

describe('createPositionReporter', () => {
  it('saves nothing until the video plays from where it starts', async () => {
    const reporter = reporterFrom(1800);

    // The video says 0 before it moves to its start, and may land just beside it
    reporter.handleTimeUpdate(0);
    expect(reporter.position()).toBe(1800);
    reporter.handleTimeUpdate(1800.02);
    await reporter.savePosition();

    expect(received).toEqual([]);
  });

  it('saves every 10 seconds of video, and a jump of as much at once', async () => {
    const reporter = reporterFrom(0);

    for (const second of [4, 8, 10, 14, 19, 20, 600, 30]) {
      reporter.handleTimeUpdate(second);
      // Lets the report reach the API before the video goes on
      await new Promise(resolve => {
        setTimeout(resolve);
      });
    }

    expect(received).toEqual([10, 20, 600, 30]);
  });

  it('saves the last position on its Instance once the app signed in to another one', async () => {
    const reporter = reporterFrom(0);
    reporter.handleTimeUpdate(4);

    client.setConfig({baseUrl: 'https://other.example.com'});
    await reporter.savePosition();

    expect(requestedUrls).toEqual([`${INSTANCE}/api/screen/position`]);
  });

  it('saves a pause once, however often the app reports it', async () => {
    const reporter = reporterFrom(0);

    reporter.handleTimeUpdate(4);
    await reporter.savePosition();
    await reporter.savePosition();

    expect(received).toEqual([4]);
  });

  it('saves the start of the Credits at once, however little the video moved', async () => {
    const reporter = reporterFrom(0, 220);

    reporter.handleTimeUpdate(219.5);
    await reporter.savePosition();
    reporter.handleTimeUpdate(219.9);
    await reporter.savePosition();
    expect(received).toEqual([219.5]);
    reporter.handleTimeUpdate(220.1);
    await vi.waitUntil(() => received.length === 2);
    reporter.handleTimeUpdate(220.4);
    await reporter.savePosition();

    expect(received).toEqual([219.5, 220.1]);
  });

  it('saves the start of the Credits after the report on its way', async () => {
    let answerFirst: (response: Response) => void = () => undefined;
    answer = () =>
      new Promise(resolve => {
        answerFirst = resolve;
      });
    const reporter = reporterFrom(0, 220);

    reporter.handleTimeUpdate(219.5);
    await vi.waitUntil(() => received.length === 1);
    reporter.handleTimeUpdate(220.1);
    // As the Player does once it moved on
    const saved = reporter.savePosition();
    answer = async () => new Response(null, {status: 204});
    answerFirst(new Response(null, {status: 204}));
    await saved;

    expect(received).toEqual([219.5, 220.1]);
  });

  it('sends one report at a time, then only the latest position', async () => {
    let answerFirst: (response: Response) => void = () => undefined;
    answer = () =>
      new Promise(resolve => {
        answerFirst = resolve;
      });
    const reporter = reporterFrom(0);

    reporter.handleTimeUpdate(10);
    await vi.waitUntil(() => received.length === 1);
    reporter.handleTimeUpdate(20);
    reporter.handleTimeUpdate(32);
    const saved = reporter.savePosition();
    expect(received).toEqual([10]);
    answer = async () => new Response(null, {status: 204});
    answerFirst(new Response(null, {status: 204}));
    await saved;

    expect(received).toEqual([10, 32]);
  });

  it.each([
    ['the API refuses one', async () => new Response(null, {status: 500})],
    ['the network is down', () => Promise.reject(new TypeError('Failed to fetch'))],
  ])('goes on once %s', async (_reason, fail) => {
    const reporter = reporterFrom(0);

    answer = fail;
    reporter.handleTimeUpdate(10);
    await expect(reporter.savePosition()).resolves.toBeUndefined();
    answer = async () => new Response(null, {status: 204});
    reporter.handleTimeUpdate(20);
    await reporter.savePosition();

    expect(received).toEqual([10, 20]);
    expect(handlePlayingElsewhere).not.toHaveBeenCalled();
  });

  it('says when the API refuses a report as the User plays elsewhere, then stops', async () => {
    const reporter = reporterFrom(0);

    answer = async () =>
      Response.json({code: 'playing_elsewhere', message: 'Playing elsewhere'}, {status: 409});
    reporter.handleTimeUpdate(10);
    await reporter.savePosition();
    reporter.handleTimeUpdate(20);
    await reporter.savePosition();

    expect(received).toEqual([10]);
    expect(handlePlayingElsewhere).toHaveBeenCalledOnce();
    await expect(reporter.hasSession()).resolves.toBe(false);
  });

  it('asks whether it still has the session, also of a video that did not move', async () => {
    const reporter = reporterFrom(1800);
    await expect(reporter.hasSession()).resolves.toBe(true);
    expect(received).toEqual([1800]);

    answer = () => Promise.reject(new TypeError('Failed to fetch'));
    await expect(reporter.hasSession()).resolves.toBe(true);

    answer = async () =>
      Response.json({code: 'playing_elsewhere', message: 'Playing elsewhere'}, {status: 409});
    await expect(reporter.hasSession()).resolves.toBe(false);
    expect(handlePlayingElsewhere).toHaveBeenCalledOnce();
  });
});
