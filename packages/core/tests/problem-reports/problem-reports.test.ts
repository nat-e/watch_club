import {MutationObserver, QueryObserver} from '@tanstack/react-query';
import {client, type PlaybackMedia, type ProblemReport} from '@watchclub/api';
import {afterEach, describe, expect, it, vi} from 'vitest';
import {createI18n} from '../../src/l10n';
import type {RemoteChoices} from '../../src/playback-sessions/remote';
import {
  archiveProblemReportMutation,
  type PlayingOnScreen,
  problemReportDetails,
  problemReportsQuery,
  reportedPlaybackOnScreen,
} from '../../src/problem-reports/problem-reports';
import {createQueryClient} from '../../src/query-client';

client.setConfig({baseUrl: 'https://watchclub.example.com'});

const t = createI18n('en-US').getFixedT('en-US', 'core');

// biome-ignore-start lint/style/useNamingConvention: the API's fields are snake_case
const EPISODE: PlaybackMedia = {
  id: 'media',
  title: 'The Umbrella',
  group_number: 1,
  number_in_group: 3,
};
const REPORT: ProblemReport = {
  id: 'report',
  category: 'picture_quality',
  comment: null,
  reported_by: {id: 'ada', username: 'ada', profile_picture_id: null},
  reported_at: '2001-01-01T00:00:00Z',
  archived_at: null,
  media_file_id: 'file',
  file_name: 'Corner Booth S01E03.mkv',
  titles: {
    content: {
      id: 'content',
      content_type: 'tv_show',
      external_id: '9000004',
      title: 'Corner Booth',
    },
    media: [EPISODE],
    parts: [],
    image: null,
  },
  position_seconds: 2537.6,
  audio: 'English',
  subtitles: 'Off',
  quality: 'Auto (720p)',
  device: 'Living Room',
};
// biome-ignore-end lint/style/useNamingConvention: the API's fields are snake_case

describe('reportedPlaybackOnScreen', () => {
  const pick = () => undefined;
  const offeredQuality: RemoteChoices = {
    options: [{id: '720p', label: '720p'}],
    selectedId: '720p',
    pick,
  };
  const remote: PlayingOnScreen = {
    mediaFileId: 'file',
    positionSeconds: 61.5,
    screen: {name: 'Living Room'},
    audio: {options: [{id: 'en', label: 'English'}], selectedId: 'en', pick},
    subtitles: {
      options: [
        {id: null, label: 'Off'},
        {id: 'fr', label: 'French'},
      ],
      selectedId: null,
      pick,
    },
    forcedSubtitles: null,
    quality: offeredQuality,
  };

  it('names what the Screen plays, no subtitles included', () => {
    expect(reportedPlaybackOnScreen(remote)).toEqual({
      mediaFileId: 'file',
      positionSeconds: 61.5,
      audio: 'English',
      subtitles: 'Off',
      quality: '720p',
      device: 'Living Room',
    });
  });

  it('names the forced subtitles that show while subtitles are off', () => {
    const playback = reportedPlaybackOnScreen({...remote, forcedSubtitles: 'English (forced)'});

    expect(playback.subtitles).toBe('English (forced)');
  });

  it('leaves out the audio of a video without sound, and a choice it has no name for', () => {
    const quality = {...offeredQuality, selectedId: '480p'};

    const playback = reportedPlaybackOnScreen({...remote, audio: null, quality});

    expect(playback.audio).toBeNull();
    expect(playback.quality).toBeNull();
  });

  it('leaves out the Quality of a Player in a browser', () => {
    expect(reportedPlaybackOnScreen({...remote, quality: null}).quality).toBeNull();
  });
});

describe('problemReportDetails', () => {
  const detailsOf = (changes: Partial<ProblemReport>) =>
    problemReportDetails({...REPORT, ...changes}, t, 'en-US');
  const labelsOf = (changes: Partial<ProblemReport>) =>
    detailsOf(changes).facts.map(({label}) => label);

  it('names the video, what was wrong, and what the Screen showed', () => {
    const details = detailsOf({});

    expect(details.title).toBe('The Umbrella');
    expect(details.subtitle).toBe('Corner Booth · S01E03');
    expect(details.categoryName).toBe('Picture quality');
    expect(details.facts).toEqual([
      {label: 'Reported by', value: `ada, ${details.reportedAt}`},
      {label: 'Time in video', value: '42:17'},
      {label: 'Audio', value: 'English'},
      {label: 'Subtitles', value: 'Off'},
      {label: 'Quality', value: 'Auto (720p)'},
      {label: 'Device', value: 'Living Room'},
      {label: 'File', value: 'Corner Booth S01E03.mkv'},
    ]);
  });

  it('plays the video at the second of the report, the first one included', () => {
    expect(detailsOf({}).playAt).toEqual({
      mediaFileId: 'file',
      seconds: 2537,
      label: 'Play at 42:17',
    });
    // biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
    expect(detailsOf({position_seconds: 0}).playAt?.seconds).toBe(0);
  });

  it("says that the video didn't load, and leaves out the other facts it doesn't know", () => {
    const unknown: Partial<ProblemReport> = {
      // biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
      position_seconds: null,
      audio: null,
      subtitles: null,
      quality: null,
    };

    expect(detailsOf(unknown).facts[1]).toEqual({label: 'Time in video', value: "Didn't load"});
    expect(labelsOf(unknown)).toEqual(['Reported by', 'Time in video', 'Device', 'File']);
    expect(detailsOf(unknown).playAt).toBeNull();
  });

  it("goes by the file's name once it's Unmatched, and can't play it", () => {
    const details = detailsOf({titles: null});

    expect(details.title).toBe('Corner Booth S01E03.mkv');
    expect(details.subtitle).toBeNull();
    expect(details.playAt).toBeNull();
  });

  it('says when an archived report was archived', () => {
    // biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
    expect(labelsOf({archived_at: '2002-01-01T00:00:00Z'})).toContain('Archived');
  });
});

describe('archiveProblemReportMutation', () => {
  afterEach(() => {
    vi.unstubAllGlobals();
  });

  it('reloads the open and the archived reports', async () => {
    let isArchived = false;
    vi.stubGlobal('fetch', async (request: Request) => {
      if (request.method === 'PUT') {
        isArchived = true;
        return new Response(null, {status: 204});
      }
      const wantsArchived = new URL(request.url).searchParams.get('archived') === 'true';
      return Response.json(wantsArchived === isArchived ? [REPORT] : []);
    });
    const queryClient = createQueryClient();
    const open = new QueryObserver(queryClient, problemReportsQuery(/* isArchived= */ false));
    const archived = new QueryObserver(queryClient, problemReportsQuery(/* isArchived= */ true));
    open.subscribe(() => undefined);
    archived.subscribe(() => undefined);
    await vi.waitFor(() => {
      expect(open.getCurrentResult().data).toEqual([REPORT]);
      expect(archived.getCurrentResult().data).toEqual([]);
    });

    await new MutationObserver(queryClient, archiveProblemReportMutation).mutate('report');

    expect(open.getCurrentResult().data).toEqual([]);
    expect(archived.getCurrentResult().data).toEqual([REPORT]);
    queryClient.clear();
  });
});
