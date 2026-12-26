import type {ProblemCategory} from '@watchclub/api';
import {
  AudioLinesIcon,
  BugIcon,
  CaptionsIcon,
  EllipsisIcon,
  FileQuestionMarkIcon,
  ImageIcon,
  type LucideIcon,
  SnailIcon,
} from 'lucide-react';

/** The icon of each thing that can be wrong with a video. */
export const PROBLEM_CATEGORY_ICONS: Record<ProblemCategory, LucideIcon> = {
  audio: AudioLinesIcon,
  subtitles: CaptionsIcon,
  // biome-ignore lint/style/useNamingConvention: the API's categories are snake_case
  picture_quality: ImageIcon,
  slow: SnailIcon,
  // biome-ignore lint/style/useNamingConvention: the API's categories are snake_case
  wrong_video: FileQuestionMarkIcon,
  player: BugIcon,
  other: EllipsisIcon,
};
