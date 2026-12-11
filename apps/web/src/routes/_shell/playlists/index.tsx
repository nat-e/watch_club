import {createFileRoute} from '@tanstack/react-router';
import {useMyPlaylists} from '@watchclub/core/playlists/playlists';
import {OpenFirstItem} from '@/components/layouts/split-view';

/**
 * Playlists while the User hasn't picked one. As in the Phoenix app, the first opens where the
 * list shows beside it; elsewhere the list shows alone.
 */
export const Route = createFileRoute('/_shell/playlists/')({component: OpenFirstPlaylist});

function OpenFirstPlaylist() {
  const {owned, shared} = useMyPlaylists();
  return <OpenFirstItem itemRoute="/playlists/$id" firstItemId={(owned[0] ?? shared[0])?.id} />;
}
