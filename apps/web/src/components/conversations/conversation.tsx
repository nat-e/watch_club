import {Link} from '@tanstack/react-router';
import type {Conversation} from '@watchclub/api';
import {useCurrentUser} from '@watchclub/core/accounts/current-user';
import {
  MESSAGE_MAX_LENGTH,
  useConversation,
  useMessageFormOptions,
} from '@watchclub/core/conversations/conversations';
import {
  formatClock,
  type Thread,
  type ThreadReply,
  useDayLabel,
} from '@watchclub/core/conversations/thread';
import {
  isGroup,
  useRecommendedBy,
  useRecommendedContentDetails,
  useUserName,
} from '@watchclub/core/conversations/words';
import {formatRelativeTime} from '@watchclub/core/l10n';
import {cn} from 'cn';
import {ArrowLeftIcon, SendHorizontalIcon} from 'lucide-react';
import {Fragment, type RefObject, useEffect, useRef, useState} from 'react';
import {useTranslation} from 'react-i18next';
import {contentLink} from '@/components/contents/content-page';
import {Poster} from '@/components/contents/poster';
import {SizedImage} from '@/components/contents/sized-image';
import {RecommendedIt, UserAvatar} from '@/components/conversations/people';
import {useAppForm} from '@/components/forms/form';
import {PlayOrRequestButton} from '@/components/requests/play-or-request-button';
import {SomethingWentWrong} from '@/components/something-went-wrong';
import {Badge} from '@/components/ui/badge';
import {Button, buttonVariants} from '@/components/ui/button';
import {Input} from '@/components/ui/input';

/**
 * An open Conversation, as in the Phoenix app. First, on the Content's dimmed backdrop: who
 * recommended it to whom, its title, the recommendation's text and Play, or Request while it's
 * missing from the Library. Once Play scrolls away, a bar keeps the poster, the title and Play.
 * Then the replies, with a line where the User's unread ones start, and the field to post one.
 * Opening it marks it read.
 */
export function ConversationView({conversationId}: {conversationId: string}) {
  const {t} = useTranslation('core');
  const {status, conversation, thread, retry} = useConversation(conversationId);
  const messagesRef = useRef<HTMLDivElement>(null);
  const heroPlayRef = useRef<HTMLSpanElement>(null);
  const isPlayScrolledAway = useIsScrolledAway(heroPlayRef, messagesRef, thread !== undefined);
  useScrollToNewReplies(messagesRef, thread?.replies.at(-1)?.message.id);

  if (status === 'not_found') {
    return (
      <p role="alert" className="p-6 text-muted-foreground">
        {t($ => $.core.conversations.notFound)}
      </p>
    );
  }
  if (status === 'failed') {
    return (
      <div className="flex flex-col items-start gap-2 p-6">
        <SomethingWentWrong />
        <Button variant="secondary" onClick={retry}>
          {t($ => $.core.controls.tryAgain)}
        </Button>
      </div>
    );
  }
  if (!conversation || !thread) {
    return null;
  }

  return (
    <section
      aria-label={t($ => $.core.conversations.conversationAbout, {
        title: conversation.content.title,
      })}
      data-collapsed={isPlayScrolledAway ? '' : undefined}
      className="group/conversation relative flex min-h-0 min-w-0 flex-1 flex-col"
    >
      <CompactBar conversation={conversation} thread={thread} />
      <div
        ref={messagesRef}
        className="relative flex min-h-0 flex-1 flex-col overflow-y-auto px-page pt-related pb-group [scrollbar-color:var(--color-accent)_transparent] [scrollbar-width:thin] *:shrink-0 @4xl/split-view:px-cluster"
      >
        <Hero conversation={conversation} thread={thread} playRef={heroPlayRef} />
        <Replies conversation={conversation} thread={thread} />
      </div>
      <Composer conversationId={conversation.id} />
    </section>
  );
}

/**
 * Returns whether the element has scrolled out of the scrolling area, such as the header's Play,
 * after which the compact bar shows.
 */
function useIsScrolledAway(
  target: RefObject<Element | null>,
  root: RefObject<Element | null>,
  isShown: boolean,
): boolean {
  const [isScrolledAway, setIsScrolledAway] = useState(false);
  useEffect(() => {
    const element = target.current;
    if (!isShown || !element) {
      return;
    }
    const observer = new IntersectionObserver(
      ([entry]) => {
        setIsScrolledAway(entry !== undefined && !entry.isIntersecting);
      },
      {root: root.current},
    );
    observer.observe(element);
    return () => {
      observer.disconnect();
    };
  }, [target, root, isShown]);
  return isScrolledAway;
}

/**
 * Scrolls to the line above the first unread reply once the Conversation shows, or else to the
 * end, and to the end when a reply comes, such as the User's own.
 */
function useScrollToNewReplies(
  messagesRef: RefObject<HTMLElement | null>,
  lastReplyId?: string,
): void {
  const shownLastReplyId = useRef<string | null | undefined>(undefined);
  useEffect(() => {
    const messages = messagesRef.current;
    if (!messages) {
      return;
    }
    const isFirstShow = shownLastReplyId.current === undefined;
    const hasNewReply = (lastReplyId ?? null) !== shownLastReplyId.current;
    shownLastReplyId.current = lastReplyId ?? null;
    if (!hasNewReply) {
      return;
    }

    const unreadLine = isFirstShow ? messages.querySelector('[data-unread]') : null;
    if (unreadLine) {
      unreadLine.scrollIntoView({block: 'center'});
    } else {
      messages.scrollTop = messages.scrollHeight;
    }
  }, [messagesRef, lastReplyId]);
}

/** The link back to the list, where the list isn't beside the Conversation. */
function BackToInbox({className}: {className?: string}) {
  const {t} = useTranslation('core');
  const label = t($ => $.core.conversations.backToInbox);
  return (
    <Link
      to="/inbox"
      aria-label={label}
      title={label}
      className={cn(
        buttonVariants({variant: 'ghost', size: 'icon'}),
        '-ml-related rounded-full text-foreground pointer-coarse:size-touch-target @4xl/split-view:hidden',
        className,
      )}
    >
      <ArrowLeftIcon />
    </Link>
  );
}

/**
 * On the Content's dimmed backdrop, centered: who recommended it to whom and when, New until the
 * User has read it, the Content's title, which opens its page, its details, the recommendation's text
 * as a big quote, then Play.
 */
function Hero({
  conversation,
  thread,
  playRef,
}: {
  conversation: Conversation;
  thread: Thread;
  playRef: RefObject<HTMLSpanElement | null>;
}) {
  const {t, i18n} = useTranslation('core');
  const contentDetails = useRecommendedContentDetails();
  const {content} = conversation;
  const {recommendation} = thread;

  return (
    <div className="relative isolate -mx-page -mt-related overflow-hidden @4xl/split-view:-mx-cluster">
      {content.backdrop && (
        <SizedImage
          image={content.backdrop}
          width="full"
          className="absolute inset-0 -z-10 size-full object-cover"
        />
      )}
      <span className="absolute inset-0 -z-10 bg-background/80" />
      <div className="flex flex-col items-center gap-group px-page pt-related pb-group text-center @4xl/split-view:px-cluster @4xl/split-view:pt-cluster">
        <BackToInbox className="self-start" />
        <div className="min-w-0 text-sm text-muted-foreground">
          <RecommendedIt
            participants={conversation.participants}
            recommender={recommendation.author}
          />
          <span className="ml-related inline-flex items-center gap-tight align-middle text-xs text-subtle-foreground">
            {formatRelativeTime(recommendation.posted_at, i18n.language)}
            {thread.isRecommendationNew && (
              <Badge variant="highlight" size="sm">
                {t($ => $.core.conversations.new)}
              </Badge>
            )}
          </span>
        </div>
        <div className="flex flex-col">
          <h2 className="font-heading text-2xl font-semibold text-balance @3xl:text-3xl">
            <Link {...contentLink(content)} className="hover:underline">
              {content.title}
            </Link>
          </h2>
          <span className="text-sm text-muted-foreground">
            {contentDetails(content).join(' · ')}
          </span>
        </div>
        {recommendation.text !== null && (
          <RecommendationText text={recommendation.text} className="max-w-readable text-lg" />
        )}
        {/* On a solid background, so the backdrop doesn't show through it while it's disabled */}
        <span ref={playRef} className="flex min-w-64 rounded-md bg-background">
          <PlayOrRequestButton content={content} />
        </span>
      </div>
    </div>
  );
}

/** Once the header's Play scrolls away: back, the poster, the title, who recommended it, and Play. */
function CompactBar({conversation, thread}: {conversation: Conversation; thread: Thread}) {
  const user = useCurrentUser();
  const recommendedBy = useRecommendedBy();
  const {content} = conversation;

  return (
    <div className="absolute inset-x-0 top-0 z-20 hidden items-center gap-group border-b border-border-subtle bg-background px-page py-related group-data-collapsed/conversation:flex @4xl/split-view:px-cluster">
      <BackToInbox />
      <Poster image={content.poster} width={40} className="w-10 rounded-md" />
      <div className="flex min-w-0 flex-1 flex-col">
        <Link {...contentLink(content)} className="truncate font-semibold hover:underline">
          {content.title}
        </Link>
        <span className="truncate text-xs text-muted-foreground">
          {recommendedBy(thread.recommendation.author, user.id)}
        </span>
      </div>
      {/* On phones, only its icon: a label would squeeze the title */}
      <span className="md:hidden">
        <PlayOrRequestButton content={content} size="icon" />
      </span>
      <span className="flex rounded-md bg-background max-md:hidden">
        <PlayOrRequestButton content={content} size="default" />
      </span>
    </div>
  );
}

/** The text sent with a recommendation, between the quote marks of the page's language. */
export function RecommendationText({text, className}: {text: string; className?: string}) {
  return (
    <q
      className={cn(
        'block whitespace-pre-line before:text-highlight before:content-[open-quote] after:text-highlight after:content-[close-quote]',
        className,
      )}
    >
      {text}
    </q>
  );
}

/**
 * The replies, with each day's label, which sticks while its replies scroll, and a line above the
 * first the User hadn't read. A run of replies by one Participant shows their avatar and name
 * once, in a group.
 */
function Replies({conversation, thread}: {conversation: Conversation; thread: Thread}) {
  const {t} = useTranslation('core');
  const dayLabel = useDayLabel();
  const inGroup = isGroup(conversation);

  return (
    <div role="log" className="flex flex-col">
      {thread.replies.map(reply => (
        <Fragment key={reply.message.id}>
          {reply.startsDay && (
            <Badge
              variant="secondary"
              size="sm"
              className="sticky top-related z-10 my-related self-center group-data-collapsed/conversation:top-22"
            >
              {dayLabel(reply.message.posted_at)}
            </Badge>
          )}
          {reply.startsUnread && (
            <p
              data-unread
              className="-mx-page my-related bg-secondary py-tight text-center text-xs font-semibold text-muted-foreground @4xl/split-view:-mx-cluster"
            >
              {t($ => $.core.conversations.unreadMessages, {count: thread.unreadReplyCount})}
            </p>
          )}
          <MessageBubble reply={reply} inGroup={inGroup} />
        </Fragment>
      ))}
    </div>
  );
}

/**
 * A reply, in a bubble with its time inside, on the right when it's the User's. A gap on the other
 * side keeps long ones apart on phones. In a group, the first of a run by somebody else has their
 * avatar and name.
 */
function MessageBubble({reply, inGroup}: {reply: ThreadReply; inGroup: boolean}) {
  const {i18n} = useTranslation();
  const userName = useUserName();
  const {message, isMine, startsRun} = reply;
  const showsAuthor = inGroup && !isMine;

  return (
    <div
      className={cn(
        'flex items-start gap-related',
        isMine ? 'justify-end pl-section' : 'pr-section',
        startsRun ? 'mt-group' : 'mt-tight',
      )}
    >
      {showsAuthor && (
        <div className="w-7 shrink-0">{startsRun && <UserAvatar user={message.author} />}</div>
      )}
      <div
        className={cn(
          'relative max-w-readable min-w-0 rounded-control px-related py-tight text-sm text-foreground',
          isMine ? 'bg-selected' : 'bg-secondary',
        )}
      >
        {showsAuthor && startsRun && (
          <span className="block text-xs font-semibold text-muted-foreground">
            {userName(message.author)}
          </span>
        )}
        <span className="break-words whitespace-pre-line">{message.text}</span>
        {/* Room for the time on the last line */}
        <span className="inline-block w-16" />
        <span className="absolute right-related bottom-tight text-xs text-subtle-foreground">
          {formatClock(message.posted_at, i18n.language)}
        </span>
      </div>
    </div>
  );
}

/** The field to post a Message, under the replies, and Send, which waits for some text. */
function Composer({conversationId}: {conversationId: string}) {
  const {t} = useTranslation('core');
  const form = useAppForm(useMessageFormOptions(conversationId));
  const sendLabel = t($ => $.core.conversations.send);

  return (
    <div className="border-t border-border-subtle px-page py-related @4xl/split-view:px-cluster">
      <form.AppForm>
        <form.Form className="flex items-start gap-related">
          <div className="flex min-w-0 flex-1 flex-col gap-tight">
            <form.Field name="text">
              {field => (
                <Input
                  aria-label={t($ => $.core.conversations.message)}
                  placeholder={t($ => $.core.conversations.messagePlaceholder)}
                  autoComplete="off"
                  maxLength={MESSAGE_MAX_LENGTH}
                  value={field.value}
                  onChange={event => {
                    field.handleChange(event.target.value);
                  }}
                  // `!`, as the class merger doesn't know the theme's sizes and would keep the field's own
                  className="h-control-lg!"
                />
              )}
            </form.Field>
            <form.FormError />
          </div>
          <form.Subscribe selector={state => state.isSubmitting || state.values.text.trim() === ''}>
            {isDisabled => (
              <Button
                type="submit"
                size="icon-lg"
                disabled={isDisabled}
                aria-label={sendLabel}
                title={sendLabel}
              >
                <SendHorizontalIcon />
              </Button>
            )}
          </form.Subscribe>
        </form.Form>
      </form.AppForm>
    </div>
  );
}
