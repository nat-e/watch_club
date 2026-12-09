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
  formatClockOrDay,
  type Thread,
  type ThreadReply,
  useDayLabel,
} from '@watchclub/core/conversations/thread';
import {
  isGroup,
  useRecommendedContentFacts,
  useRecommendedIt,
  useUserName,
} from '@watchclub/core/conversations/words';
import {cn} from 'cn';
import {ArrowLeftIcon, SendHorizontalIcon} from 'lucide-react';
import {Fragment, type RefObject, useEffect, useRef, useState} from 'react';
import {useTranslation} from 'react-i18next';
import {contentLink} from '@/components/contents/content-page';
import {Poster} from '@/components/contents/poster';
import {SizedImage} from '@/components/contents/sized-image';
import {UserAvatar} from '@/components/conversations/user-avatar';
import {useAppForm} from '@/components/forms/form';
import {PlayOrRequestButton} from '@/components/requests/play-or-request-button';
import {SomethingWentWrong} from '@/components/something-went-wrong';
import {Badge} from '@/components/ui/badge';
import {Button, buttonVariants} from '@/components/ui/button';
import {SidebarTrigger} from '@/components/ui/sidebar';
import {Textarea} from '@/components/ui/textarea';

/** The height of the Conversation's bar, under which its header's title scrolls */
const BAR_HEIGHT_PX = 64;

/**
 * An open Conversation: its header with the Content and the recommendation, then the replies, and
 * the field to post one. It opens at the first unread reply, or at the latest, and marks the
 * Conversation read.
 */
export function ConversationView({conversationId}: {conversationId: string}) {
  const {t} = useTranslation('core');
  const {status, conversation, thread, retry} = useConversation(conversationId);
  const rootRef = useRef<HTMLElement>(null);
  const titleRef = useRef<HTMLHeadingElement>(null);
  useScrollToNewReplies(rootRef, thread?.replies.length);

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
      ref={rootRef}
      aria-label={t($ => $.core.conversations.conversationAbout, {
        title: conversation.content.title,
      })}
      className="@container flex flex-1 shrink-0 flex-col"
    >
      <ConversationBar conversation={conversation} titleRef={titleRef} />
      <RecommendationHeader conversation={conversation} thread={thread} titleRef={titleRef} />
      <Replies conversation={conversation} thread={thread} />
      <Composer conversationId={conversationId} />
      <div data-conversation-end />
    </section>
  );
}

/**
 * Scrolls to the first unread reply, or to the latest, once the Conversation shows, and to the
 * latest when one comes, such as the User's own.
 */
function useScrollToNewReplies(rootRef: RefObject<HTMLElement | null>, replyCount?: number): void {
  const shownReplyCount = useRef<number | undefined>(undefined);
  useEffect(() => {
    if (replyCount === undefined) {
      return;
    }
    const root = rootRef.current;
    const isFirstShow = shownReplyCount.current === undefined;
    const hasNewReplies = replyCount > (shownReplyCount.current ?? 0);
    shownReplyCount.current = replyCount;
    if (!hasNewReplies) {
      return;
    }

    const unreadLine = isFirstShow ? root?.querySelector('[data-unread]') : null;
    if (unreadLine) {
      unreadLine.scrollIntoView({block: 'center'});
    } else {
      root?.querySelector('[data-conversation-end]')?.scrollIntoView({block: 'end'});
    }
  }, [rootRef, replyCount]);
}

/**
 * The bar over the Conversation: on phones, the button that slides the sidebar in, then Back to
 * the Inbox where the list isn't beside it. Once the header's title scrolls under it, it shows the
 * Content's poster and title.
 */
function ConversationBar({
  conversation,
  titleRef,
}: {
  conversation: Conversation;
  titleRef: RefObject<HTMLHeadingElement | null>;
}) {
  const {t} = useTranslation('core');
  const isPastTitle = useIsScrolledUnderBar(titleRef);
  const backLabel = t($ => $.core.conversations.backToInbox);

  return (
    <div className="sticky top-0 z-10 flex h-16 shrink-0 items-center gap-2 border-b bg-background px-page">
      <SidebarTrigger className="md:hidden" />
      <Link
        to="/inbox"
        aria-label={backLabel}
        title={backLabel}
        className={cn(buttonVariants({variant: 'ghost', size: 'icon-sm'}), 'xl:hidden')}
      >
        <ArrowLeftIcon />
      </Link>
      {/* Screen readers read the header's title */}
      <div
        aria-hidden="true"
        className={cn(
          'flex min-w-0 flex-1 items-center gap-3 transition-opacity duration-200',
          !isPastTitle && 'opacity-0',
        )}
      >
        <Poster image={conversation.content.poster} width={32} className="w-8 rounded-sm" />
        <span className="truncate font-semibold">{conversation.content.title}</span>
      </div>
    </div>
  );
}

/** Returns whether the element has scrolled under the bar, at the top of the screen. */
function useIsScrolledUnderBar(target: RefObject<Element | null>): boolean {
  const [isUnderBar, setIsUnderBar] = useState(false);
  useEffect(() => {
    const element = target.current;
    if (!element) {
      return;
    }
    const observer = new IntersectionObserver(
      ([entry]) => {
        setIsUnderBar(
          entry !== undefined &&
            !entry.isIntersecting &&
            entry.boundingClientRect.top < BAR_HEIGHT_PX,
        );
      },
      {rootMargin: `-${BAR_HEIGHT_PX}px 0px 0px 0px`},
    );
    observer.observe(element);
    return () => {
      observer.disconnect();
    };
  }, [target]);
  return isUnderBar;
}

/**
 * On the Content's dimmed backdrop, centered: who recommended it to whom and when, New until the
 * User has read it, the Content's title, which opens its page, its facts, Play or Request, then
 * the recommendation's text.
 */
function RecommendationHeader({
  conversation,
  thread,
  titleRef,
}: {
  conversation: Conversation;
  thread: Thread;
  titleRef: RefObject<HTMLHeadingElement | null>;
}) {
  const {t, i18n} = useTranslation('core');
  const user = useCurrentUser();
  const recommendedIt = useRecommendedIt();
  const contentFacts = useRecommendedContentFacts();
  const {content} = conversation;
  const {recommendation} = thread;

  return (
    <header className="relative isolate">
      {content.backdrop && (
        <div aria-hidden="true" className="absolute inset-0 -z-10 overflow-hidden">
          <SizedImage image={content.backdrop} width="full" className="size-full object-cover" />
          <span className="absolute inset-0 bg-background/80" />
        </div>
      )}
      <div className="flex flex-col items-center gap-4 px-page pt-6 pb-8 text-center">
        <p className="flex flex-wrap items-center justify-center gap-x-2 gap-y-1 text-sm text-muted-foreground">
          <UserAvatar user={recommendation.author} size="sm" />
          <span>{recommendedIt(conversation.participants, recommendation.author, user.id)}</span>
          <span className="text-xs text-subtle-foreground">
            {formatClockOrDay(recommendation.posted_at, i18n.language)}
          </span>
          {thread.isRecommendationNew && <Badge>{t($ => $.core.conversations.new)}</Badge>}
        </p>
        <div className="flex flex-col gap-1">
          <h2
            ref={titleRef}
            className="font-heading text-3xl font-semibold text-balance @3xl:text-4xl"
          >
            <Link {...contentLink(content)} className="hover:underline">
              {content.title}
            </Link>
          </h2>
          <p className="text-sm text-muted-foreground">{contentFacts(content).join(' · ')}</p>
        </div>
        {/* On a solid background, so the backdrop doesn't show through it while it's disabled */}
        <span className="flex w-full max-w-sm rounded-md bg-background">
          <PlayOrRequestButton content={content} />
        </span>
        {recommendation.text !== null && (
          <RecommendationText text={recommendation.text} className="max-w-readable text-lg" />
        )}
      </div>
    </header>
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
 * The replies, by day, with a line above the first the User hadn't read. A run of replies by one
 * Participant shows their avatar and name once, in a group.
 */
function Replies({conversation, thread}: {conversation: Conversation; thread: Thread}) {
  const {t} = useTranslation('core');
  const dayLabel = useDayLabel();
  const inGroup = isGroup(conversation);

  return (
    <div role="log" className="mx-auto flex w-full max-w-panel flex-1 flex-col px-page pt-2 pb-6">
      {thread.replies.map(reply => (
        <Fragment key={reply.message.id}>
          {reply.startsDay && (
            <Badge variant="secondary" className="mt-6 mb-2 self-center">
              {dayLabel(reply.message.posted_at)}
            </Badge>
          )}
          {reply.startsUnread && (
            <p
              data-unread
              className="mt-6 mb-2 flex items-center gap-3 text-xs font-semibold text-primary"
            >
              <span className="h-px flex-1 bg-primary-border" />
              {t($ => $.core.conversations.unreadMessages, {count: thread.unreadReplyCount})}
              <span className="h-px flex-1 bg-primary-border" />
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
 * side keeps long ones apart. In a group, the first of a run by somebody else has their avatar and
 * name.
 */
function MessageBubble({reply, inGroup}: {reply: ThreadReply; inGroup: boolean}) {
  const {i18n} = useTranslation();
  const userName = useUserName();
  const {message, isMine, startsRun} = reply;
  const showsAuthor = inGroup && !isMine;

  return (
    <div
      className={cn(
        'flex items-start gap-2',
        isMine ? 'justify-end pl-12' : 'pr-12',
        startsRun ? 'mt-4' : 'mt-1',
      )}
    >
      {showsAuthor && (
        <div aria-hidden="true" className="w-6 shrink-0">
          {startsRun && <UserAvatar user={message.author} size="sm" />}
        </div>
      )}
      <div
        className={cn(
          'relative max-w-readable min-w-0 rounded-control px-3 py-2 text-base md:text-sm',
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
        <span className="absolute right-3 bottom-2 text-xs text-subtle-foreground">
          {formatClock(message.posted_at, i18n.language)}
        </span>
      </div>
    </div>
  );
}

/**
 * The field to post a Message, at the bottom of the screen. Enter sends it, and Shift+Enter starts
 * a new line.
 */
function Composer({conversationId}: {conversationId: string}) {
  const {t} = useTranslation('core');
  const form = useAppForm(useMessageFormOptions(conversationId));
  const sendLabel = t($ => $.core.conversations.send);

  return (
    <form.AppForm>
      <form.Form className="sticky bottom-0 z-10 border-t bg-background">
        <div className="mx-auto flex w-full max-w-panel flex-col gap-1 px-page py-3">
          <div className="flex items-end gap-2">
            <form.Field name="text">
              {field => (
                <Textarea
                  aria-label={t($ => $.core.conversations.message)}
                  placeholder={t($ => $.core.conversations.messagePlaceholder)}
                  autoComplete="off"
                  rows={1}
                  maxLength={MESSAGE_MAX_LENGTH}
                  value={field.value}
                  onChange={event => {
                    field.handleChange(event.target.value);
                  }}
                  onKeyDown={event => {
                    if (
                      event.key === 'Enter' &&
                      !event.shiftKey &&
                      !event.nativeEvent.isComposing
                    ) {
                      event.preventDefault();
                      void form.handleSubmit();
                    }
                  }}
                  className="max-h-40 min-h-10 resize-none"
                />
              )}
            </form.Field>
            <form.Subscribe
              selector={state => state.isSubmitting || state.values.text.trim() === ''}
            >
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
          </div>
          <form.FormError />
        </div>
      </form.Form>
    </form.AppForm>
  );
}
