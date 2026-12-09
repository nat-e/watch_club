import {Link} from '@tanstack/react-router';
import type {ConversationSummary} from '@watchclub/api';
import {useCurrentUser} from '@watchclub/core/accounts/current-user';
import {
  correspondentOf,
  isGroup,
  useLastMessagePreview,
} from '@watchclub/core/conversations/conversations';
import {formatClockOrDay} from '@watchclub/core/conversations/thread';
import {cn} from 'cn';
import {InboxIcon} from 'lucide-react';
import type {ReactNode} from 'react';
import {useTranslation} from 'react-i18next';
import {Poster} from '@/components/contents/poster';
import {UserAvatar} from '@/components/conversations/user-avatar';
import {Page} from '@/components/layouts/page';
import {AvatarGroup, AvatarGroupCount} from '@/components/ui/avatar';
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

/**
 * The User's Conversations, the one with the latest Message first, with the open one highlighted.
 * While none is open, the first is highlighted where it shows beside the list, on wide screens.
 */
export function ConversationList({
  conversations,
  openId,
}: {
  conversations: ConversationSummary[];
  /** The open Conversation's ID, if any */
  openId?: string;
}) {
  const {t} = useTranslation('core');
  return (
    <ul aria-label={t($ => $.core.conversations.title)} className="flex flex-col gap-px">
      {conversations.map((conversation, index) => (
        <li key={conversation.id}>
          <ConversationRow
            conversation={conversation}
            isOpen={conversation.id === openId}
            isOpenBeside={openId === undefined && index === 0}
          />
        </li>
      ))}
    </ul>
  );
}

/**
 * A Conversation in the list: the Content's poster with the avatar of whom the User talks with,
 * the Content's title and when the last Message came, then that Message and how many the User
 * hasn't read.
 */
function ConversationRow({
  conversation,
  isOpen,
  isOpenBeside,
}: {
  conversation: ConversationSummary;
  isOpen: boolean;
  /** Whether it shows beside the list on wide screens, though the User didn't pick it */
  isOpenBeside: boolean;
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
      className={cn(
        'flex items-center gap-4 rounded-md p-2 transition-colors hover:bg-accent focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-ring',
        isOpen && 'bg-selected hover:bg-selected',
        isOpenBeside && 'xl:bg-selected',
      )}
    >
      <span className="relative shrink-0">
        <Poster image={conversation.content.poster} width={48} className="w-12" />
        {/* Over the poster's corner, so it doesn't push the text */}
        <AvatarGroup className="absolute -right-1 -bottom-2">
          <UserAvatar user={correspondent.user} size="sm" />
          {isGroup(conversation) && correspondent.othersCount > 0 && (
            <AvatarGroupCount
              title={t($ => $.core.conversations.andOthers, {count: correspondent.othersCount})}
              className="text-xs font-semibold text-foreground"
            >
              {`+${correspondent.othersCount}`}
            </AvatarGroupCount>
          )}
        </AvatarGroup>
      </span>
      <span className="flex min-w-0 flex-1 flex-col gap-1">
        <span className="flex items-baseline gap-2">
          <span className="min-w-0 flex-1 truncate font-semibold">
            {conversation.content.title}
          </span>
          <span
            className={cn(
              'shrink-0 text-xs',
              unreadCount > 0 ? 'font-semibold text-primary' : 'text-subtle-foreground',
            )}
          >
            {formatClockOrDay(conversation.last_message.posted_at, i18n.language)}
          </span>
        </span>
        <span className="flex items-center gap-2">
          <span className="min-w-0 flex-1 truncate text-sm text-muted-foreground">
            {lastMessagePreview(conversation, user.id)}
          </span>
          {unreadCount > 0 && (
            <UnreadCount
              count={unreadCount}
              label={t($ => $.core.conversations.unreadMessages, {count: unreadCount})}
            />
          )}
        </span>
      </span>
    </Link>
  );
}

/** The number of unread Messages, which `label` says to screen readers. */
function UnreadCount({count, label}: {count: number; label: string}): ReactNode {
  return (
    <>
      <Badge aria-hidden="true">{count}</Badge>
      <span className="sr-only">{label}</span>
    </>
  );
}
