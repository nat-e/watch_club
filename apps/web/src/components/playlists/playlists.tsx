import {Link} from '@tanstack/react-router';
import type {Playlist} from '@watchclub/api';
import {cn} from 'cn';
import {ArrowLeftIcon, ListIcon, PlusIcon} from 'lucide-react';
import type {ReactNode} from 'react';
import {useTranslation} from 'react-i18next';
import {Page} from '@/components/layouts/page';
import {PlaylistLink} from '@/components/playlists/playlist-link';
import {Button, buttonVariants} from '@/components/ui/button';
import {
  Empty,
  EmptyContent,
  EmptyDescription,
  EmptyHeader,
  EmptyMedia,
  EmptyTitle,
} from '@/components/ui/empty';
import {SidebarTrigger} from '@/components/ui/sidebar';

/**
 * The Playlists page's bar, as `Page` draws it. While a Playlist is open where the list isn't
 * beside it, Back leads to the list; elsewhere on phones, its button slides the sidebar in.
 */
export function PlaylistsBar({isOpen}: {isOpen: boolean}) {
  const {t} = useTranslation(['web', 'core']);
  const backLabel = t($ => $.web.playlists.backToPlaylists);
  return (
    <header className="sticky top-0 z-10 flex h-16 shrink-0 items-center gap-2 border-b bg-background px-page">
      {isOpen ? (
        <Link
          to="/playlists"
          aria-label={backLabel}
          title={backLabel}
          className={cn(
            buttonVariants({variant: 'ghost', size: 'icon'}),
            '-ml-related rounded-full text-foreground pointer-coarse:size-touch-target @4xl/split-view:hidden',
          )}
        >
          <ArrowLeftIcon />
        </Link>
      ) : (
        <SidebarTrigger className="md:hidden" />
      )}
      <h1 className="truncate text-base font-semibold md:flex-1">
        {t($ => $.core.playlists.title)}
      </h1>
    </header>
  );
}

/** The Playlists page while the User has no Playlist: what they're for, and New playlist. */
export function NoPlaylists({onNew}: {onNew: () => void}) {
  const {t} = useTranslation('core');
  return (
    <Page title={t($ => $.core.playlists.title)}>
      <Empty>
        <EmptyHeader>
          <EmptyMedia variant="icon">
            <ListIcon />
          </EmptyMedia>
          <EmptyTitle>{t($ => $.core.playlists.noPlaylistsTitle)}</EmptyTitle>
          <EmptyDescription>{t($ => $.core.playlists.noPlaylistsDescription)}</EmptyDescription>
        </EmptyHeader>
        <EmptyContent>
          <Button variant="secondary" onClick={onNew}>
            <PlusIcon />
            {t($ => $.core.playlists.newPlaylist)}
          </Button>
        </EmptyContent>
      </Empty>
    </Page>
  );
}

/**
 * The User's Playlists, with the open one selected: theirs, the oldest first, with New, then those
 * shared with them, the last shared first, when there are some.
 */
export function PlaylistList({
  owned,
  shared,
  onNew,
}: {
  owned: Playlist[];
  shared: Playlist[];
  onNew: () => void;
}) {
  const {t} = useTranslation('core');
  return (
    <div className="flex flex-col gap-group px-related py-group">
      <PlaylistGroup
        title={t($ => $.core.playlists.yourPlaylists)}
        playlists={owned}
        action={
          // Its negative margins keep this heading as tall as Shared with you's
          <Button variant="ghost" size="sm" onClick={onNew} className="-my-related">
            <PlusIcon />
            {t($ => $.core.playlists.new)}
          </Button>
        }
      />
      {shared.length > 0 && (
        <PlaylistGroup title={t($ => $.core.playlists.sharedWithYou)} playlists={shared} />
      )}
    </div>
  );
}

/** A titled group of Playlists in the list, with a small button beside its title, if any. */
function PlaylistGroup({
  title,
  playlists,
  action,
}: {
  title: string;
  playlists: Playlist[];
  action?: ReactNode;
}) {
  return (
    <div className="flex flex-col gap-tight">
      <div className="flex items-center justify-between gap-related">
        <h2 className="px-related text-xs font-semibold tracking-wider text-subtle-foreground uppercase">
          {title}
        </h2>
        {action}
      </div>
      {playlists.length > 0 && (
        <ul className="flex flex-col gap-px">
          {playlists.map(playlist => (
            <li key={playlist.id}>
              <PlaylistLink playlist={playlist} />
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}
