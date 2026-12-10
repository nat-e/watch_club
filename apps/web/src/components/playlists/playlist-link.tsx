/**
 * A Playlist in a list, on the Playlists page and on a Content's page, as in the Phoenix app: its
 * poster, its name, what it holds, and whether it's private or who else has it.
 */
import {Link} from '@tanstack/react-router';
import type {Playlist} from '@watchclub/api';
import {useCurrentUser} from '@watchclub/core/accounts/current-user';
import {othersWithPlaylist} from '@watchclub/core/playlists/playlists';
import {useContentCounts, usePlaylistName} from '@watchclub/core/playlists/words';
import {ListIcon, LockIcon} from 'lucide-react';
import {useTranslation} from 'react-i18next';
import {Poster} from '@/components/contents/poster';
import {UserAvatars} from '@/components/conversations/people';
import {Badge} from '@/components/ui/badge';

/**
 * A Playlist's poster, which is its last added Content's, or a list while it's empty, then its name
 * and a line under it, such as what it holds.
 */
export function PlaylistSummary({playlist, line}: {playlist: Playlist; line: string}) {
  const playlistName = usePlaylistName();
  return (
    <>
      <Poster
        image={playlist.poster}
        width={32}
        placeholderIcon={ListIcon}
        className="w-8 rounded-md"
      />
      <span className="flex min-w-0 flex-1 flex-col">
        <span className="truncate text-sm font-semibold">{playlistName(playlist)}</span>
        <span className="truncate text-xs text-muted-foreground">{line}</span>
      </span>
    </>
  );
}

/**
 * The link that opens a Playlist: its summary with what it holds, New while it's Shared Unseen,
 * then a lock while it's private, or the avatars of the others who have it. It shows selected while
 * the Playlist is open beside the list.
 */
export function PlaylistLink({playlist}: {playlist: Playlist}) {
  const {t} = useTranslation('core');
  const user = useCurrentUser();
  const contentCounts = useContentCounts();
  const others = othersWithPlaylist(playlist, user.id);

  return (
    <Link
      to="/playlists/$id"
      params={{id: playlist.id}}
      // The router marks the link to the open Playlist as the current page
      className="flex min-h-touch-target items-center gap-related rounded-control p-related transition-colors hover:bg-accent focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-ring aria-[current=page]:bg-selected"
    >
      <PlaylistSummary playlist={playlist} line={contentCounts(playlist.content_counts)} />
      {playlist.is_shared_unseen && (
        <Badge variant="highlight" size="sm">
          {t($ => $.core.playlists.new)}
        </Badge>
      )}
      {others.length === 0 ? (
        <span className="shrink-0">
          <LockIcon aria-hidden="true" className="size-icon-sm text-subtle-foreground" />
          <span className="sr-only">{t($ => $.core.playlists.private)}</span>
        </span>
      ) : (
        <UserAvatars users={others} ring="ring-background" />
      )}
    </Link>
  );
}
