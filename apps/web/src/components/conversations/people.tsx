/**
 * The Participants of a Conversation, as the web app shows them, as in the Phoenix app: who
 * recommended the Content to whom, with their avatars in the sentence.
 */
import type {UserSummary} from '@watchclub/api';
import {useCurrentUser} from '@watchclub/core/accounts/current-user';
import {useRecommendationWords} from '@watchclub/core/conversations/words';
import type {ReactNode} from 'react';
import {Trans, useTranslation} from 'react-i18next';
import {UserAvatar, UserAvatars} from '@/components/accounts/user-avatar';

/**
 * "[avatar] remy recommended it to [avatars] you and lea", or "You recommended it to [avatars]
 * lea", as a Conversation's header says it.
 */
export function RecommendedIt({
  participants,
  recommender,
}: {
  participants: readonly UserSummary[];
  /** Who recommended it, or null once they're deleted */
  recommender: UserSummary | null;
}) {
  const {t} = useTranslation('core');
  const user = useCurrentUser();
  const recommendationWords = useRecommendationWords();
  const words = recommendationWords(participants, recommender, user.id);
  const values = {recommender: words.recommender, recipients: words.recipients};
  const components = {
    recommender: <Recommender user={recommender} />,
    recipients: <Recipients users={words.recipientUsers} ring="ring-background" />,
  };

  return words.isYours ? (
    <Trans
      t={t}
      i18nKey={$ => $.core.conversations.youRecommendedItTo}
      values={values}
      components={components}
    />
  ) : (
    <Trans
      t={t}
      i18nKey={$ => $.core.conversations.recommendedItTo}
      values={values}
      components={components}
    />
  );
}

/** "remy recommended it", or "You recommended it", as a Conversation's card says it. */
export function RecommenderWords({
  participants,
  recommender,
}: {
  participants: readonly UserSummary[];
  recommender: UserSummary | null;
}) {
  const {t} = useTranslation('core');
  const user = useCurrentUser();
  const recommendationWords = useRecommendationWords();
  const words = recommendationWords(participants, recommender, user.id);
  return words.isYours ? (
    <Trans t={t} i18nKey={$ => $.core.recommend.youRecommendedIt} />
  ) : (
    <Trans
      t={t}
      i18nKey={$ => $.core.recommend.recommenderRecommendedIt}
      values={{recommender: words.recommender}}
      components={{recommender: <span className="font-semibold text-foreground" />}}
    />
  );
}

/** "to [avatars] you and lea", as a Conversation's card says it, on the card's surface. */
export function ToRecipients({
  participants,
  recommender,
}: {
  participants: readonly UserSummary[];
  recommender: UserSummary | null;
}) {
  const {t} = useTranslation('core');
  const user = useCurrentUser();
  const recommendationWords = useRecommendationWords();
  const words = recommendationWords(participants, recommender, user.id);
  return (
    <Trans
      t={t}
      i18nKey={$ => $.core.recommend.toRecipients}
      values={{recipients: words.recipients}}
      components={{recipients: <Recipients users={words.recipientUsers} ring="ring-card" />}}
    />
  );
}

/** The recommender in a sentence: their avatar, then their name, which `children` holds. */
function Recommender({user, children}: {user: UserSummary | null; children?: ReactNode}) {
  return (
    <span className="inline-flex items-center gap-tight align-middle">
      <UserAvatar user={user} size="sm" />
      <span className="font-semibold text-foreground">{children}</span>
    </span>
  );
}

/**
 * The recipients in a sentence: their avatars, overlapping, then their names, which `children`
 * holds. The avatars' ring is the surface they're on.
 */
function Recipients({
  users,
  ring,
  children,
}: {
  users: readonly UserSummary[];
  ring: 'ring-background' | 'ring-card';
  children?: ReactNode;
}) {
  return (
    <span>
      <UserAvatars users={users} ring={ring} className="mr-tight align-middle" />
      {children}
    </span>
  );
}
