import {Link} from '@tanstack/react-router';
import type {Content, ConversationSummary} from '@watchclub/api';
import {useCurrentUser} from '@watchclub/core/accounts/current-user';
import {useConversationsAbout} from '@watchclub/core/conversations/conversations';
import {formatClockOrDay} from '@watchclub/core/conversations/thread';
import {
  recipientsOf,
  useRecipientNames,
  useRecommenderWords,
  useRecommendHint,
} from '@watchclub/core/conversations/words';
import {SendIcon} from 'lucide-react';
import {useId, useState} from 'react';
import {useTranslation} from 'react-i18next';
import {RecommendationText} from '@/components/conversations/conversation';
import {RecommendDialog} from '@/components/conversations/recommend-dialog';
import {UserAvatar, UserAvatars} from '@/components/conversations/user-avatar';
import {ScrollRow} from '@/components/scroll-row';

/**
 * The User's Conversations about the Content, on its page, as cards in a row that scrolls
 * sideways, then the card that opens Recommend, which starts another.
 */
export function ConversationsSection({content}: {content: Content}) {
  const {t} = useTranslation('core');
  const headingId = useId();
  const {conversations, recommenderIds} = useConversationsAbout(content.id);
  const recommendHint = useRecommendHint(content.content_type);
  const [isRecommending, setIsRecommending] = useState(false);

  return (
    <section aria-labelledby={headingId} className="flex min-w-0 flex-col gap-4">
      <h2 id={headingId} className="font-heading text-xl font-semibold">
        {t($ => $.core.conversations.title)}
      </h2>
      <ScrollRow list>
        {conversations.map(conversation => (
          <li key={conversation.id} className="flex w-80 shrink-0">
            <ConversationCard conversation={conversation} />
          </li>
        ))}
        <li className="flex w-80 shrink-0">
          <button
            type="button"
            aria-haspopup="dialog"
            onClick={() => {
              setIsRecommending(true);
            }}
            className="flex w-full items-center gap-4 rounded-lg border border-primary-border bg-primary/5 p-4 text-left shadow-card transition-colors hover:border-primary"
          >
            <span className="grid size-10 shrink-0 place-items-center rounded-full border border-primary-border text-primary">
              <SendIcon className="size-4" />
            </span>
            <span className="flex min-w-0 flex-col gap-1">
              <span className="font-semibold text-primary">
                {t($ => $.core.recommend.recommend)}
              </span>
              <span className="text-sm text-muted-foreground">{recommendHint}</span>
            </span>
          </button>
        </li>
      </ScrollRow>
      <RecommendDialog
        content={content}
        recommenderIds={recommenderIds}
        open={isRecommending}
        onOpenChange={setIsRecommending}
      />
    </section>
  );
}

/**
 * A Conversation read as a sentence: who recommended it and when, its text as a quote, then whom
 * to. It opens the Conversation in the Inbox.
 */
function ConversationCard({conversation}: {conversation: ConversationSummary}) {
  const {t, i18n} = useTranslation('core');
  const user = useCurrentUser();
  const recommenderWords = useRecommenderWords();
  const recipientNames = useRecipientNames();
  const {recommendation} = conversation;
  const recipients = recipientsOf(conversation.participants, recommendation.author, user.id);

  return (
    <Link
      to="/inbox/$id"
      params={{id: conversation.id}}
      className="flex w-full flex-col gap-4 rounded-lg border bg-card p-4 text-left shadow-card transition-colors hover:bg-accent"
    >
      <span className="flex flex-col gap-2">
        <span className="flex items-center gap-2 text-sm">
          <UserAvatar user={recommendation.author} size="sm" />
          <span className="min-w-0 flex-1 truncate text-muted-foreground">
            {recommenderWords(recommendation.author, user.id)}
          </span>
          <span className="shrink-0 text-xs text-subtle-foreground">
            {formatClockOrDay(recommendation.posted_at, i18n.language)}
          </span>
        </span>
        {recommendation.text !== null && (
          <RecommendationText text={recommendation.text} className="line-clamp-3 text-lg" />
        )}
      </span>
      <span className="mt-auto flex items-center gap-2 text-xs text-muted-foreground">
        <UserAvatars users={recipients} />
        <span className="line-clamp-2">
          {t($ => $.core.recommend.toRecipients, {
            recipients: recipientNames(recipients, user.id),
          })}
        </span>
      </span>
    </Link>
  );
}
