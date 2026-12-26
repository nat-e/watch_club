/**
 * The screen that reports a problem, as the Player and the Remote open it: what the Screen shows goes
 * in its route, so it stays the same while the video goes on.
 */
import type {ProblemCategory} from '@watchclub/api';
import {parsePosition} from '@watchclub/core/playback/player';
import type {ReportedPlayback} from '@watchclub/core/problem-reports/problem-reports';
import {router, useLocalSearchParams} from 'expo-router';

/** The parameters of the route: without what isn't known. */
// biome-ignore lint/style/useConsistentTypeDefinitions: Expo Router's parameters take any key, unlike an interface
type ReportProblemParams = {
  mediaFileId: string;
  device: string;
  /** The second of the video */
  t?: string;
  audio?: string;
  subtitles?: string;
  quality?: string;
  category?: ProblemCategory;
};

/** Opens the screen that reports a problem with this, with what's wrong already picked, if any. */
export function openReportProblem(
  {mediaFileId, device, positionSeconds, audio, subtitles, quality}: ReportedPlayback,
  initialCategory: ProblemCategory | null = null,
): void {
  const params: ReportProblemParams = {
    mediaFileId,
    device,
    t: positionSeconds === null ? undefined : String(positionSeconds),
    audio: audio ?? undefined,
    subtitles: subtitles ?? undefined,
    quality: quality ?? undefined,
    category: initialCategory ?? undefined,
  };
  router.push({pathname: '/report-problem/[mediaFileId]', params});
}

/** Returns what `openReportProblem` opened the screen with. */
export function useReportedProblem(): {
  playback: ReportedPlayback;
  initialCategory: ProblemCategory | null;
} {
  const params = useLocalSearchParams<ReportProblemParams>();
  return {
    playback: {
      mediaFileId: params.mediaFileId,
      device: params.device,
      positionSeconds: parsePosition(params.t) ?? null,
      audio: params.audio ?? null,
      subtitles: params.subtitles ?? null,
      quality: params.quality ?? null,
    },
    initialCategory: params.category ?? null,
  };
}
