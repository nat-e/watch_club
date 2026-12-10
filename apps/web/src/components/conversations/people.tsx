/**
 * The Participants of a Conversation, as the web app shows them, as in the Phoenix app: their
 * avatars, and who recommended the Content to whom, with their avatars in the sentence.
 */
import type {UserSummary} from '@watchclub/api';
import {useCurrentUser} from '@watchclub/core/accounts/current-user';
import {useRecommendationWords, useUserName} from '@watchclub/core/conversations/words';
import {cn} from 'cn';
import {UserRoundIcon} from 'lucide-react';
import type {ReactNode} from 'react';
import {Trans, useTranslation} from 'react-i18next';
import {Avatar, AvatarFallback} from '@/components/ui/avatar';

/**
 * A User's avatar: their initial in white on their own color, or a blank one once they're deleted.
 * Their name shows on hover. Screen readers skip it: the text beside it names them.
 */
export function UserAvatar({
  user,
  size = 'default',
  className,
}: {
  /** The User, or null once they're deleted */
  user: UserSummary | null;
  size?: 'default' | 'sm' | 'lg';
  className?: string;
}) {
  const userName = useUserName();
  return (
    <Avatar size={size} title={userName(user)} aria-hidden="true" className={className}>
      {user === null ? (
        // A deleted User has no color
        <AvatarFallback userId="" className="bg-muted">
          <UserRoundIcon className="size-[60%] text-subtle-foreground" />
        </AvatarFallback>
      ) : (
        <AvatarFallback userId={user.id}>
          {/* Usernames are lowercase ASCII, so their first character is a letter or digit */}
          {user.username.slice(0, 1).toUpperCase()}
        </AvatarFallback>
      )}
    </Avatar>
  );
}

/**
 * Small avatars of several Users, overlapping, such as those who have a Playlist. Their ring is the
 * surface they're on, which sets them apart.
 */
export function UserAvatars({
  users,
  ring,
  className,
}: {
  users: readonly UserSummary[];
  ring: 'ring-background' | 'ring-card';
  className?: string;
}) {
  return (
    <span className={cn('inline-flex shrink-0 items-center -space-x-1.5', className)}>
      {users.map(user => (
        <UserAvatar key={user.id} user={user} size="sm" className={cn('ring-2', ring)} />
      ))}
    </span>
  );
}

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
