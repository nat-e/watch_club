import {createFileRoute} from '@tanstack/react-router';
import {playlistItemsQuery} from '@watchclub/core/playlists/playlists';
import {PlaylistView} from '@/components/playlists/playlist';

/**
 * A Playlist the User picked in Playlists, or opened from a Content's page. Its first Contents load
 * before it opens, as when the pointer rests on its link.
 */
export const Route = createFileRoute('/_shell/playlists/$id')({
  loader: ({context, params}) =>
    context.queryClient.prefetchInfiniteQuery(playlistItemsQuery(params.id)),
  component: OpenPlaylist,
});

function OpenPlaylist() {
  const {id} = Route.useParams();
  return <PlaylistView key={id} playlistId={id} />;
}
