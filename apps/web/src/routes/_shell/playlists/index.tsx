import {createFileRoute, useNavigate} from '@tanstack/react-router';
import {useMyPlaylists} from '@watchclub/core/playlists/playlists';
import {useEffect, useRef} from 'react';

/**
 * Playlists while the User hasn't picked one. As in the Phoenix app, the first opens where the
 * list shows beside it; elsewhere the list shows alone.
 */
export const Route = createFileRoute('/_shell/playlists/')({component: OpenFirstPlaylist});

function OpenFirstPlaylist() {
  const {owned, shared} = useMyPlaylists();
  const navigate = useNavigate();
  // In the Playlist's place, which only shows beside the list
  const place = useRef<HTMLDivElement>(null);
  const firstId = (owned[0] ?? shared[0])?.id;

  useEffect(() => {
    const isBesideList = place.current !== null && place.current.offsetParent !== null;
    if (firstId !== undefined && isBesideList) {
      void navigate({to: '/playlists/$id', params: {id: firstId}, replace: true});
    }
  }, [firstId, navigate]);

  return <div ref={place} />;
}
