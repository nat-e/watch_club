/**
 * A Playlist in a list, on the Playlists page and on a Content's page, as in the Phoenix app: its
 * tile, its name, what it holds, and whether it's private or who else has it.
 */
import {Link} from '@tanstack/react-router';
import type {Playlist} from '@watchclub/api';
import {useCurrentUser} from '@watchclub/core/accounts/current-user';
import {othersWithPlaylist} from '@watchclub/core/playlists/playlists';
import {useContentCounts, usePlaylistName} from '@watchclub/core/playlists/words';
import {cn} from 'cn';
import {ListIcon, LockIcon} from 'lucide-react';
import {useTranslation} from 'react-i18next';
import {SizedImage} from '@/components/contents/sized-image';
import {UserAvatars} from '@/components/conversations/people';
import {Badge} from '@/components/ui/badge';

/**
 * A Playlist's tile, then its name and a line under it, such as what it holds. The tile is the
 * last added Content's poster, cropped to a square, where the Phoenix app showed the Playlist's
 * icon, or a list while there's none. `tileClassName` sets the list's background, which must differ
 * from the surface it's on.
 */
export function PlaylistSummary({
  playlist,
  line,
  tileClassName = 'bg-secondary',
}: {
  playlist: Playlist;
  line: string;
  tileClassName?: string;
}) {
  const playlistName = usePlaylistName();
  return (
    <>
      <span
        className={cn(
          'relative grid size-control-sm shrink-0 place-items-center overflow-hidden rounded-control text-muted-foreground',
          tileClassName,
        )}
      >
        {playlist.poster ? (
          <SizedImage
            image={playlist.poster}
            width={32}
            className="absolute inset-0 size-full object-cover"
          />
        ) : (
          <ListIcon aria-hidden="true" className="size-icon-sm" />
        )}
      </span>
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
