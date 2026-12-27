import bugReportIcon from '@expo/material-symbols/bug_report.xml';
import graphicEqIcon from '@expo/material-symbols/graphic_eq.xml';
import hourglassIcon from '@expo/material-symbols/hourglass_empty.xml';
import imageIcon from '@expo/material-symbols/image.xml';
import moreIcon from '@expo/material-symbols/more_horiz.xml';
import subtitlesIcon from '@expo/material-symbols/subtitles.xml';
import unknownDocumentIcon from '@expo/material-symbols/unknown_document.xml';
import type {ProblemCategory} from '@watchclub/api';
import type {RowSymbol} from '@/components/lists/choice-rows';

/** The symbol of each thing that can be wrong with a video. */
export const PROBLEM_CATEGORY_SYMBOLS: Record<ProblemCategory, RowSymbol> = {
  audio: {ios: 'waveform', android: graphicEqIcon},
  subtitles: {ios: 'captions.bubble', android: subtitlesIcon},
  // biome-ignore lint/style/useNamingConvention: the API's categories are snake_case
  picture_quality: {ios: 'photo', android: imageIcon},
  slow: {ios: 'hourglass', android: hourglassIcon},
  // biome-ignore lint/style/useNamingConvention: the API's categories are snake_case
  wrong_video: {ios: 'questionmark.video', android: unknownDocumentIcon},
  player: {ios: 'ladybug', android: bugReportIcon},
  other: {ios: 'ellipsis', android: moreIcon},
};
