import {Link} from '@tanstack/react-router';
import type {Content, ConversationSummary} from '@watchclub/api';
import {useConversationsAbout} from '@watchclub/core/conversations/conversations';
import {useRecommendHint} from '@watchclub/core/conversations/words';
import {formatRelativeTime} from '@watchclub/core/l10n';
import {SendIcon} from 'lucide-react';
import {useId, useState} from 'react';
import {useTranslation} from 'react-i18next';
import {UserAvatar} from '@/components/accounts/user-avatar';
import {RecommendationText} from '@/components/conversations/conversation';
import {RecommenderWords, ToRecipients} from '@/components/conversations/people';
import {RecommendDialog} from '@/components/conversations/recommend-dialog';
import {ScrollRow} from '@/components/scroll-row';

/**
 * The User's Conversations about the Content, on its page, as in the Phoenix app: cards in a row
 * that scrolls sideways, then the card that opens Recommend, which starts another.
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
            className="flex w-full items-center gap-group rounded-card border border-highlight-border bg-highlight-subtle p-group text-left shadow-card transition-colors hover:border-highlight"
          >
            <span className="grid size-control-lg shrink-0 place-items-center rounded-full border border-highlight-border text-highlight">
              <SendIcon className="size-icon" />
            </span>
            <span className="flex min-w-0 flex-col gap-tight">
              <span className="font-semibold text-highlight">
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
  const {i18n} = useTranslation();
  const {recommendation} = conversation;

  return (
    <Link
      to="/inbox/$id"
      params={{id: conversation.id}}
      className="flex w-full flex-col gap-group rounded-card border border-border-subtle bg-card p-group text-left shadow-card transition-colors hover:bg-accent"
    >
      <span className="flex flex-col gap-related">
        <span className="flex items-center gap-related text-sm">
          <UserAvatar user={recommendation.author} />
          <span className="min-w-0 flex-1 truncate text-muted-foreground">
            <RecommenderWords
              participants={conversation.participants}
              recommender={recommendation.author}
            />
          </span>
          <span className="shrink-0 text-xs text-subtle-foreground">
            {formatRelativeTime(recommendation.posted_at, i18n.language)}
          </span>
        </span>
        {recommendation.text !== null && (
          <RecommendationText text={recommendation.text} className="text-lg" />
        )}
      </span>
      <span className="mt-auto line-clamp-2 text-xs text-muted-foreground">
        <ToRecipients
          participants={conversation.participants}
          recommender={recommendation.author}
        />
      </span>
    </Link>
  );
}
