import {Link} from '@tanstack/react-router';
import type {ConversationSummary} from '@watchclub/api';
import {useCurrentUser} from '@watchclub/core/accounts/current-user';
import {formatClockOrDay} from '@watchclub/core/conversations/thread';
import {correspondentOf, isGroup, useLastMessagePreview} from '@watchclub/core/conversations/words';
import {cn} from 'cn';
import {InboxIcon} from 'lucide-react';
import {useTranslation} from 'react-i18next';
import {Poster} from '@/components/contents/poster';
import {UserAvatar} from '@/components/conversations/people';
import {Page} from '@/components/layouts/page';
import {Badge} from '@/components/ui/badge';
import {buttonVariants} from '@/components/ui/button';
import {
  Empty,
  EmptyContent,
  EmptyDescription,
  EmptyHeader,
  EmptyMedia,
  EmptyTitle,
} from '@/components/ui/empty';
import {SidebarTrigger} from '@/components/ui/sidebar';

/** The Inbox's bar, as `Page` draws it: on phones, its button slides the sidebar in. */
export function InboxBar({className}: {className?: string}) {
  const {t} = useTranslation('core');
  return (
    <header
      className={cn(
        'sticky top-0 z-10 flex h-16 shrink-0 items-center gap-2 border-b bg-background px-page',
        className,
      )}
    >
      <SidebarTrigger className="md:hidden" />
      <h1 className="truncate text-base font-semibold md:flex-1">{t($ => $.core.inbox.title)}</h1>
    </header>
  );
}

/** The Inbox while the User has no Conversations: what it's for, and Browse. */
export function EmptyInbox() {
  const {t} = useTranslation('core');
  return (
    <Page title={t($ => $.core.inbox.title)}>
      <Empty>
        <EmptyHeader>
          <EmptyMedia variant="icon">
            <InboxIcon />
          </EmptyMedia>
          <EmptyTitle>{t($ => $.core.inbox.emptyTitle)}</EmptyTitle>
          <EmptyDescription>{t($ => $.core.inbox.emptyDescription)}</EmptyDescription>
        </EmptyHeader>
        <EmptyContent>
          <Link to="/browse" className={buttonVariants({variant: 'secondary'})}>
            {t($ => $.core.browse.title)}
          </Link>
        </EmptyContent>
      </Empty>
    </Page>
  );
}

/** The User's Conversations, the one with the latest Message first, with the open one selected. */
export function ConversationList({
  conversations,
  openId,
}: {
  conversations: ConversationSummary[];
  /** The open Conversation's ID, if any */
  openId?: string;
}) {
  return (
    <ul className="flex flex-col gap-px px-related pb-group md:pt-group">
      {conversations.map(conversation => (
        <li key={conversation.id}>
          <ConversationRow conversation={conversation} isOpen={conversation.id === openId} />
        </li>
      ))}
    </ul>
  );
}

/**
 * A Conversation in the list, as in the Phoenix app: the Content's poster with the avatar of whom
 * the User talks with, the Content's title and when the last Message came, then that Message and
 * how many the User hasn't read.
 */
function ConversationRow({
  conversation,
  isOpen,
}: {
  conversation: ConversationSummary;
  isOpen: boolean;
}) {
  const {t, i18n} = useTranslation('core');
  const user = useCurrentUser();
  const lastMessagePreview = useLastMessagePreview();
  const correspondent = correspondentOf(conversation, user.id);
  const unreadCount = conversation.unread_message_count;

  return (
    <Link
      to="/inbox/$id"
      params={{id: conversation.id}}
      aria-current={isOpen ? 'true' : undefined}
      className="flex items-center gap-group rounded-control p-related transition-colors hover:bg-accent focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-ring aria-[current=true]:bg-selected"
    >
      <span className="relative shrink-0">
        <Poster image={conversation.content.poster} width={48} className="w-12" />
        {/* Over the poster's corner, so it doesn't push the text */}
        <span className="absolute -right-tight -bottom-related">
          <UserAvatar user={correspondent.user} className="ring-2 ring-background" />
          {isGroup(conversation) && correspondent.othersCount > 0 && (
            <span
              title={t($ => $.core.conversations.andOthers, {count: correspondent.othersCount})}
              className="absolute top-1/2 left-full -ml-1 grid size-5 -translate-y-1/2 place-items-center rounded-full border border-border bg-secondary text-xs font-semibold text-foreground ring-2 ring-background"
            >
              {`+${correspondent.othersCount}`}
            </span>
          )}
        </span>
      </span>
      <span className="flex min-w-0 flex-1 flex-col gap-tight">
        <span className="flex items-baseline gap-related">
          <span className="min-w-0 flex-1 truncate font-semibold">
            {conversation.content.title}
          </span>
          <span
            className={cn(
              'shrink-0 text-xs',
              unreadCount > 0 ? 'font-semibold text-highlight' : 'text-subtle-foreground',
            )}
          >
            {formatClockOrDay(conversation.last_message.posted_at, i18n.language)}
          </span>
        </span>
        <span className="flex items-center gap-related">
          <span className="min-w-0 flex-1 truncate text-sm text-muted-foreground">
            {lastMessagePreview(conversation, user.id)}
          </span>
          {unreadCount > 0 && (
            <>
              <Badge variant="highlight" size="sm" aria-hidden="true">
                {unreadCount}
              </Badge>
              <span className="sr-only">
                {t($ => $.core.conversations.unreadMessages, {count: unreadCount})}
              </span>
            </>
          )}
        </span>
      </span>
    </Link>
  );
}
