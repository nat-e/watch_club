import {createFileRoute, Outlet, useParams} from '@tanstack/react-router';
import {inboxQuery, useInbox} from '@watchclub/core/conversations/conversations';
import {cn} from 'cn';
import {useTranslation} from 'react-i18next';
import {ConversationList, EmptyInbox, InboxBar} from '@/components/conversations/inbox';
import {Page} from '@/components/layouts/page';
import {SomethingWentWrong} from '@/components/something-went-wrong';
import {Button} from '@/components/ui/button';

/**
 * The Inbox, where Users see their Conversations, as in the Phoenix app: where the page is wide
 * enough, the list beside the open Conversation, the latest until the User picks another, each
 * scrolling on its own under the bar. Narrower pages show the list, or the open Conversation in
 * its place, which fills the screen on phones.
 */
export const Route = createFileRoute('/_shell/inbox')({
  loader: ({context}) => context.queryClient.prefetchQuery(inboxQuery),
  component: Inbox,
});

function Inbox() {
  const {t} = useTranslation('core');
  const inbox = useInbox();
  // The open Conversation's
  const {id: openId} = useParams({strict: false});
  const isOpen = openId !== undefined;

  if (inbox.status === 'loading') {
    return <Page title={t($ => $.core.inbox.title)} />;
  }
  if (inbox.status === 'failed') {
    return (
      <Page title={t($ => $.core.inbox.title)}>
        <div className="flex flex-col items-start gap-2">
          <SomethingWentWrong />
          <Button variant="secondary" onClick={inbox.retry}>
            {t($ => $.core.controls.tryAgain)}
          </Button>
        </div>
      </Page>
    );
  }
  if (inbox.conversations.length === 0 && !isOpen) {
    return <EmptyInbox />;
  }

  return (
    <div className="@container/inbox flex h-svh flex-col">
      <InboxBar className={cn(isOpen && 'max-md:hidden')} />
      <div className="flex min-h-0 flex-1">
        <nav
          aria-label={t($ => $.core.conversations.title)}
          className={cn(
            'w-full flex-col overflow-y-auto pb-group [scrollbar-color:var(--color-accent)_transparent] [scrollbar-width:thin] md:pt-group @4xl/inbox:flex @4xl/inbox:w-96 @4xl/inbox:shrink-0 @4xl/inbox:border-r @4xl/inbox:border-border-subtle',
            isOpen ? 'hidden' : 'flex',
          )}
        >
          <ConversationList conversations={inbox.conversations} openId={openId} />
        </nav>
        <div className={cn('min-w-0 flex-1 flex-col @4xl/inbox:flex', isOpen ? 'flex' : 'hidden')}>
          <Outlet />
        </div>
      </div>
    </div>
  );
}
