import {createFileRoute, Outlet, useParams} from '@tanstack/react-router';
import {
  markPlaylistsSeen,
  myPlaylistsQuery,
  useMyPlaylists,
} from '@watchclub/core/playlists/playlists';
import {cn} from 'cn';
import {useState} from 'react';
import {useTranslation} from 'react-i18next';
import {Page} from '@/components/layouts/page';
import {NewPlaylistDialog} from '@/components/playlists/playlist-name-dialogs';
import {NoPlaylists, PlaylistList, PlaylistsBar} from '@/components/playlists/playlists';
import {SomethingWentWrong} from '@/components/something-went-wrong';
import {Button} from '@/components/ui/button';

/**
 * Playlists, where Users keep Content and find the Playlists shared with them, as in the Phoenix
 * app: where the page is wide enough, the list beside the open Playlist, the first until the User
 * picks another, each scrolling on its own under the bar. Narrower pages show the list, or the open
 * Playlist in its place. Leaving it saves that the User saw the Shared Unseen ones.
 */
export const Route = createFileRoute('/_shell/playlists')({
  loader: ({context}) => context.queryClient.prefetchQuery(myPlaylistsQuery),
  onLeave: ({context}) => {
    void markPlaylistsSeen(context.queryClient);
  },
  component: Playlists,
});

function Playlists() {
  const {t} = useTranslation('core');
  const myPlaylists = useMyPlaylists();
  const [isCreating, setIsCreating] = useState(false);
  // The open Playlist's
  const {id: openId} = useParams({strict: false});
  const isOpen = openId !== undefined;
  const hasPlaylists = myPlaylists.owned.length > 0 || myPlaylists.shared.length > 0;
  const openNewPlaylist = () => {
    setIsCreating(true);
  };

  if (myPlaylists.status === 'loading') {
    return <Page title={t($ => $.core.playlists.title)} />;
  }
  if (myPlaylists.status === 'failed') {
    return (
      <Page title={t($ => $.core.playlists.title)}>
        <div className="flex flex-col items-start gap-2">
          <SomethingWentWrong />
          <Button variant="secondary" onClick={myPlaylists.retry}>
            {t($ => $.core.controls.tryAgain)}
          </Button>
        </div>
      </Page>
    );
  }

  return (
    <>
      {!hasPlaylists && !isOpen ? (
        <NoPlaylists onNew={openNewPlaylist} />
      ) : (
        <div className="@container/playlists flex h-svh flex-col">
          <PlaylistsBar isOpen={isOpen} />
          <div className="flex min-h-0 flex-1">
            <nav
              aria-label={t($ => $.core.playlists.title)}
              className={cn(
                'w-full flex-col overflow-y-auto pt-group pb-group [scrollbar-color:var(--color-accent)_transparent] [scrollbar-width:thin] @4xl/playlists:flex @4xl/playlists:w-96 @4xl/playlists:shrink-0 @4xl/playlists:border-r @4xl/playlists:border-border-subtle',
                isOpen ? 'hidden' : 'flex',
              )}
            >
              <PlaylistList
                owned={myPlaylists.owned}
                shared={myPlaylists.shared}
                onNew={openNewPlaylist}
              />
            </nav>
            {/* A container, so that the open Playlist lays out by its own width */}
            <div
              className={cn(
                '@container min-w-0 flex-1 flex-col overflow-y-auto [scrollbar-color:var(--color-accent)_transparent] [scrollbar-width:thin] @4xl/playlists:flex',
                isOpen ? 'flex' : 'hidden',
              )}
            >
              <Outlet />
            </div>
          </div>
        </div>
      )}
      <NewPlaylistDialog open={isCreating} onOpenChange={setIsCreating} />
    </>
  );
}
