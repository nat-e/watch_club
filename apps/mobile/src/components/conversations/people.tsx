/**
 * The Participants of a Conversation, as the mobile app shows them: who recommended the Content to
 * whom, as in the web app.
 */
import type {UserSummary} from '@watchclub/api';
import {useCurrentUser} from '@watchclub/core/accounts/current-user';
import {useRecommendationWords} from '@watchclub/core/conversations/words';
import {Trans, useTranslation} from 'react-i18next';
import {Text, View} from 'react-native';
import {UserAvatar} from '@/components/accounts/user-avatar';

/**
 * "remy recommended it to you and lea", or "You recommended it to lea", with the recommender's name
 * in bold, as a Conversation's header says it. Inside a `Text`.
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
    recommender: <Text className="font-semibold text-foreground" />,
    recipients: <Text />,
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

/**
 * "remy recommended it", or "You recommended it", with the recommender's name in bold, as a
 * Conversation's card says it. Inside a `Text`.
 */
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
      components={{recommender: <Text className="font-semibold text-foreground" />}}
    />
  );
}

/** The avatars of whom a Content was recommended to, then "to you and lea", as a card says it. */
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
    <View className="flex-row items-center gap-2">
      <View className="flex-row">
        {words.recipientUsers.map(recipient => (
          <UserAvatar key={recipient.id} user={recipient} size="sm" />
        ))}
      </View>
      <Text numberOfLines={2} className="flex-1 text-xs text-muted-foreground">
        <Trans
          t={t}
          i18nKey={$ => $.core.recommend.toRecipients}
          values={{recipients: words.recipients}}
          components={{recipients: <Text />}}
        />
      </Text>
    </View>
  );
}
