/**
 * Problem Reports: Users report what's wrong with the video they're playing, from the Player or the
 * Remote, and the Instance Administrator reads the reports and archives those they handled.
 *
 * There are no live updates: the reports load when their page opens and when the app comes back to
 * the foreground.
 */
import {formOptions} from '@tanstack/react-form';
import {mutationOptions, queryOptions, useMutation, useQuery} from '@tanstack/react-query';
import * as api from '@watchclub/api';
import type {TFunction} from 'i18next';
import {useTranslation} from 'react-i18next';
import {formatTimeAgo} from '../l10n';
import {formatPosition} from '../playback/player';
import {playingTitles, type RemoteChoices} from '../playback-sessions/remote';

/** The most characters a report's details have, without the spaces around them */
export const PROBLEM_COMMENT_MAX_LENGTH = 1_000;

/** The names of what a Screen plays, as it shows them, each null when it doesn't know it. */
export interface ShownChoices {
  audio: string | null;
  /** The name of the forced ones when they show, and of having none, such as "Off" */
  subtitles: string | null;
  quality: string | null;
}

/** The names of what plays while the video doesn't show, so nothing says them */
export const NOTHING_SHOWN: ShownChoices = {audio: null, subtitles: null, quality: null};

/**
 * The choices and the position that a Screen shows as the User reports a problem. It doesn't change once the form opened, even
 * when the video goes on.
 */
export interface ReportedPlayback extends ShownChoices {
  mediaFileId: string;
  /** Null when the video didn't load */
  positionSeconds: number | null;
  /** The browser, the phone or the TV */
  device: string;
}

/** The part of the Remote that a report keeps. */
export interface PlayingOnScreen {
  mediaFileId: string;
  screenName: string;
  positionSeconds: number;
  /** Null for a video without sound */
  audio: RemoteChoices | null;
  subtitles: RemoteChoices;
  /** The name of the forced ones that show while subtitles are off, or null without */
  forcedSubtitles: string | null;
  /** Null for a Player in a browser, whose Quality the Remote doesn't know */
  quality: RemoteChoices | null;
}

/** Returns what the Screen shows now, from the Remote. */
export function reportedPlaybackOnScreen(remote: PlayingOnScreen): ReportedPlayback {
  return {
    mediaFileId: remote.mediaFileId,
    positionSeconds: remote.positionSeconds,
    audio: remote.audio && selectedLabel(remote.audio),
    subtitles: remote.forcedSubtitles ?? selectedLabel(remote.subtitles),
    quality: remote.quality && selectedLabel(remote.quality),
    device: remote.screenName,
  };
}

function selectedLabel({options, selectedId}: RemoteChoices): string | null {
  return options.find(option => option.id === selectedId)?.label ?? null;
}

/** A kind of problem with a video, with its name for the User. */
export interface NamedProblemCategory {
  category: api.ProblemCategory;
  name: string;
}

/** The kinds of problems with a video, in the order to show them: the vaguest last */
const PROBLEM_CATEGORIES: readonly api.ProblemCategory[] = [
  'audio',
  'subtitles',
  'picture_quality',
  'slow',
  'wrong_video',
  'player',
  'other',
];

/** Returns what can be wrong with a video, in the order to show it. */
export function useProblemCategories(): NamedProblemCategory[] {
  const {t} = useTranslation('core');
  const names = problemCategoryNames(t);
  return PROBLEM_CATEGORIES.map(category => ({category, name: names[category]}));
}

function problemCategoryNames(t: TFunction<'core'>): Record<api.ProblemCategory, string> {
  return {
    audio: t($ => $.core.problemCategories.audio),
    subtitles: t($ => $.core.problemCategories.subtitles),
    // biome-ignore-start lint/style/useNamingConvention: the API's categories are snake_case
    picture_quality: t($ => $.core.problemCategories.pictureQuality),
    slow: t($ => $.core.problemCategories.slow),
    wrong_video: t($ => $.core.problemCategories.wrongVideo),
    // biome-ignore-end lint/style/useNamingConvention: the API's categories are snake_case
    player: t($ => $.core.problemCategories.player),
    other: t($ => $.core.problemCategories.other),
  };
}

/** The values of the form that reports a problem. */
interface ReportProblemFormValues {
  /** Null until the User picks what's wrong */
  category: api.ProblemCategory | null;
  /** The details, optional */
  comment: string;
}

/**
 * Returns the options of the form that reports a problem with what a Screen plays, for each app's
 * `useAppForm`: what's wrong, which is `initialCategory` at first, and the details. Once it's
 * reported, `onReported` gets the words that thank the User.
 */
export function useReportProblemFormOptions(
  playback: ReportedPlayback,
  initialCategory: api.ProblemCategory | null,
  onReported: (confirmation: string) => void,
) {
  const {t} = useTranslation('core');
  const report = useMutation(reportProblemMutation);
  const defaultValues: ReportProblemFormValues = {category: initialCategory, comment: ''};
  const pickCategory = t($ => $.core.reportProblem.pickCategory);
  const commentTooLong = t($ => $.core.reportProblem.detailsTooLong, {
    max: PROBLEM_COMMENT_MAX_LENGTH,
  });

  return formOptions({
    defaultValues,
    validators: [
      {
        // On submit only: nothing is picked at first
        triggers: [],
        run: ({value, createErrorMap}) => {
          const errors = createErrorMap();
          if (value.category === null) {
            errors.fields.category = pickCategory;
          }
          // Counts the characters as the server does: `length` counts most emoji as 2
          if ([...value.comment.trim()].length > PROBLEM_COMMENT_MAX_LENGTH) {
            errors.fields.comment = commentTooLong;
          }
          return errors;
        },
      },
    ],
    onSubmit: async ({value, createValidationError}) => {
      if (value.category === null) {
        return createValidationError({fields: {category: pickCategory}});
      }
      try {
        await report.mutateAsync(newProblemReport(playback, value.category, value.comment));
      } catch (error) {
        if (api.hasCode(error, 'comment_too_long')) {
          return createValidationError({fields: {comment: commentTooLong}});
        }
        if (api.hasCode(error, 'not_found')) {
          return createValidationError(t($ => $.core.player.notFound));
        }
        return createValidationError(t($ => $.core.errors.somethingWentWrong));
      }
      onReported(t($ => $.core.reportProblem.reported));
      return null;
    },
  });
}

/** Returns the report as the API takes it. */
function newProblemReport(
  playback: ReportedPlayback,
  category: api.ProblemCategory,
  comment: string,
): api.NewProblemReport {
  return {
    // biome-ignore-start lint/style/useNamingConvention: the API's fields are snake_case
    media_file_id: playback.mediaFileId,
    category,
    comment,
    position_seconds: playback.positionSeconds,
    audio: playback.audio,
    subtitles: playback.subtitles,
    quality: playback.quality,
    device: playback.device,
    // biome-ignore-end lint/style/useNamingConvention: the API's fields are snake_case
  };
}

/** The mutation that reports a problem. */
const reportProblemMutation = mutationOptions({
  mutationFn: async (report: api.NewProblemReport) => {
    await api.reportProblem({body: report, throwOnError: true});
  },
  // Fails at once when the device is offline, so the form says so and keeps what the User wrote
  networkMode: 'always',
});

/** Returns the query of the open or the archived Problem Reports, the newest first. */
export function problemReportsQuery(isArchived: boolean) {
  return queryOptions(api.listProblemReportsOptions({query: {archived: isArchived}}));
}

/** The Problem Reports, as their page shows them. */
export interface ProblemReportsScreen {
  /** The progress of loading them: they load when the page opens */
  status: 'loading' | 'failed' | 'done';
  /** The newest first */
  reports: api.ProblemReport[];
  /** Loads them again, after it failed */
  retry: () => void;
}

/** Returns the open or the archived Problem Reports. */
export function useProblemReports(isArchived: boolean): ProblemReportsScreen {
  const query = useQuery(problemReportsQuery(isArchived));
  return {
    status: query.data ? 'done' : query.isError ? 'failed' : 'loading',
    reports: query.data ?? [],
    retry: () => {
      void query.refetch();
    },
  };
}

/** The mutation that archives a Problem Report, then reloads the open and the archived ones. */
export const archiveProblemReportMutation = mutationOptions({
  mutationFn: async (reportId: string) => {
    await api.archiveProblemReport({
      // biome-ignore lint/style/useNamingConvention: the API's path parameters are snake_case
      path: {problem_report_id: reportId},
      throwOnError: true,
    });
  },
  onSuccess: async (_result, _reportId, _onMutateResult, {client}) => {
    // The key without `archived` matches both lists
    await client.invalidateQueries({queryKey: api.listProblemReportsQueryKey()});
  },
});

/** A Problem Report in words, for its row and its page. */
export interface ProblemReportDetails {
  /** The video's, or its file's name once it's Unmatched */
  title: string;
  /** Such as "Corner Booth · S06E15", or null for a Movie */
  subtitle: string | null;
  image: api.Image | null;
  categoryName: string;
  /** When it was reported, such as "2 hours ago" */
  reportedAt: string;
  /** The link that plays the video at that moment, or null when its time isn't known or it can't play */
  playAt: {mediaFileId: string; seconds: number; label: string} | null;
  /** The facts known of the report, in the order to show them */
  facts: ProblemReportFact[];
}

/** Something known of a Problem Report, such as its Device. */
export interface ProblemReportFact {
  label: string;
  value: string;
}

/** Returns the Problem Report in words. */
export function useProblemReportDetails(report: api.ProblemReport): ProblemReportDetails {
  const {t, i18n} = useTranslation('core');
  return problemReportDetails(report, t, i18n.language);
}

/** Returns the Problem Report in words, in the language that `t` translates to. */
export function problemReportDetails(
  report: api.ProblemReport,
  t: TFunction<'core'>,
  language: string,
): ProblemReportDetails {
  const {titles, position_seconds: positionSeconds} = report;
  const {title, subtitle} = titles
    ? playingTitles(titles.content.title, titles, number => t($ => $.core.player.part, {number}))
    : {title: report.file_name, subtitle: null};
  const reportedAt = formatTimeAgo(report.reported_at, language);

  let playAt: ProblemReportDetails['playAt'] = null;
  if (titles !== null && positionSeconds !== null) {
    playAt = {
      mediaFileId: report.media_file_id,
      seconds: Math.floor(positionSeconds),
      label: t($ => $.core.problemReports.playAt, {time: formatPosition(positionSeconds)}),
    };
  }

  const facts = [
    {
      label: t($ => $.core.problemReports.reportedBy),
      value: t($ => $.core.problemReports.reporterAndTime, {
        name: report.reported_by.username,
        time: reportedAt,
      }),
    },
    {
      label: t($ => $.core.problemReports.timeInVideo),
      value:
        positionSeconds === null
          ? t($ => $.core.problemReports.didntLoad)
          : formatPosition(positionSeconds),
    },
    {label: t($ => $.core.player.audio), value: report.audio},
    {label: t($ => $.core.player.subtitles), value: report.subtitles},
    {label: t($ => $.core.player.quality), value: report.quality},
    {label: t($ => $.core.problemReports.device), value: report.device},
    {label: t($ => $.core.problemReports.file), value: report.file_name},
    {
      label: t($ => $.core.problemReports.archived),
      value: report.archived_at && formatTimeAgo(report.archived_at, language),
    },
  ];

  return {
    title,
    subtitle,
    image: titles?.image ?? null,
    categoryName: problemCategoryNames(t)[report.category],
    reportedAt,
    playAt,
    facts: facts.flatMap(({label, value}) => (value === null ? [] : [{label, value}])),
  };
}
