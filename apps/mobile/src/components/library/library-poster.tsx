import type {LibraryContent} from '@watchclub/api';
import {posterDetails} from '@watchclub/core/contents/content';
import {usePosterRecommenders} from '@watchclub/core/conversations/words';
import {useWatchBadge} from '@watchclub/core/watch-progress/watch-progress';
import {useTranslation} from 'react-i18next';
import {PosterCard} from '@/components/contents/poster-card';
import {PlayOrRequestCircle} from '@/components/requests/play-or-request-button';

/**
 * The poster of a Content in the Library, in Browse and on Home, `width` points wide, with who
 * recommended it to the User, its badge, its details and its Play or Request button.
 */
export function LibraryPoster({content, width}: {content: LibraryContent; width: number}) {
  const {i18n} = useTranslation('core');
  const watchBadge = useWatchBadge(content);
  const recommenders = usePosterRecommenders(content.recommenders);
  return (
    <PosterCard
      content={content}
      width={width}
      details={posterDetails(content, i18n.language)}
      watchBadge={watchBadge}
      recommenders={recommenders}
      action={<PlayOrRequestCircle content={content} />}
    />
  );
}
