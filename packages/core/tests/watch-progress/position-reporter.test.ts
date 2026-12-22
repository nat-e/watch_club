import {client, type PlayerPosition} from '@watchclub/api';
import {afterEach, beforeEach, describe, expect, it, vi} from 'vitest';
import {createPositionReporter} from '../../src/watch-progress/position-reporter';

client.setConfig({baseUrl: 'https://watchclub.example.com'});

/** The positions the API received, in order */
let received: number[];

beforeEach(() => {
  received = [];
  vi.stubGlobal('fetch', async (request: Request) => {
    const body: PlayerPosition = await request.json();
    received.push(body.position_seconds);
    return new Response(null, {status: 204});
  });
});

afterEach(() => {
  vi.unstubAllGlobals();
});

describe('createPositionReporter', () => {
  it('saves nothing until the video plays from where it starts', async () => {
    const reporter = createPositionReporter('file', 1800);

    // The video says 0 before it moves to its start, and may land just beside it
    reporter.handleProgress(0);
    reporter.handleProgress(1800.02);
    reporter.report();
    await reporter.waitForReports();

    expect(received).toEqual([]);
  });

  it('saves every 10 seconds of video, and a jump at once', async () => {
    const reporter = createPositionReporter('file', 0);

    for (let second = 1; second <= 25; second += 1) {
      reporter.handleProgress(second);
    }
    reporter.handleProgress(600);
    reporter.handleProgress(30);
    await reporter.waitForReports();

    expect(received).toEqual([10, 20, 600, 30]);
  });

  it('saves a pause once, however often the app reports it', async () => {
    const reporter = createPositionReporter('file', 0);

    reporter.handleProgress(4);
    reporter.report();
    reporter.report();
    await reporter.waitForReports();

    expect(received).toEqual([4]);
  });

  it('saves the whole length once the video ends, even just after a report', async () => {
    const reporter = createPositionReporter('file', 0);

    reporter.handleProgress(59.9);
    reporter.handleEnded(60.1);
    reporter.report();
    await reporter.waitForReports();

    expect(received).toEqual([59.9, 61]);
  });

  it('sends one report at a time, and goes on after one fails', async () => {
    const answers: Array<(response: Response) => void> = [];
    vi.stubGlobal(
      'fetch',
      () =>
        new Promise<Response>(resolve => {
          answers.push(resolve);
        }),
    );
    const reporter = createPositionReporter('file', 0);

    reporter.handleProgress(10);
    reporter.handleProgress(20);
    await vi.waitUntil(() => answers.length === 1);
    answers[0]?.(new Response(null, {status: 500}));
    await vi.waitUntil(() => answers.length === 2);
    answers[1]?.(new Response(null, {status: 204}));

    await expect(reporter.waitForReports()).resolves.toBeUndefined();
  });
});
