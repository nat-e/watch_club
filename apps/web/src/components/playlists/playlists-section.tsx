import type {Content} from '@watchclub/api';
import {useContentPlaylists} from '@watchclub/core/playlists/playlists';
import {useAddToPlaylistHint} from '@watchclub/core/playlists/words';
import {ListIcon, ListPlusIcon} from 'lucide-react';
import {useId, useState} from 'react';
import {useTranslation} from 'react-i18next';
import {AddToPlaylistDialog} from '@/components/playlists/add-to-playlist-dialog';
import {PlaylistLink} from '@/components/playlists/playlist-link';
import {Button} from '@/components/ui/button';
import {
  Empty,
  EmptyContent,
  EmptyDescription,
  EmptyHeader,
  EmptyMedia,
  EmptyTitle,
} from '@/components/ui/empty';

/**
 * The User's Playlists that hold the Content, on its page, as in the Phoenix app: each opens the
 * Playlist, and Add to playlist puts it in others or takes it out. While none holds it, what
 * Playlists are for, and Add to playlist.
 */
export function PlaylistsSection({content}: {content: Content}) {
  const {t} = useTranslation('core');
  const headingId = useId();
  const {isLoading, holding, editable} = useContentPlaylists(content.id);
  const addToPlaylistHint = useAddToPlaylistHint(content.content_type);
  const [isAdding, setIsAdding] = useState(false);
  const openAddToPlaylist = () => {
    setIsAdding(true);
  };

  return (
    <section aria-labelledby={headingId} className="flex max-w-readable min-w-0 flex-col gap-4">
      <div className="flex items-center justify-between gap-group">
        <h2 id={headingId} className="font-heading text-xl font-semibold">
          {t($ => $.core.playlists.inPlaylists)}
        </h2>
        {holding.length > 0 && (
          <Button variant="secondary" size="sm" aria-haspopup="dialog" onClick={openAddToPlaylist}>
            <ListPlusIcon />
            {t($ => $.core.playlists.addToPlaylist)}
          </Button>
        )}
      </div>
      {isLoading ? null : holding.length > 0 ? (
        <ul className="-mx-related flex flex-col gap-px">
          {holding.map(playlist => (
            <li key={playlist.id}>
              <PlaylistLink playlist={playlist} />
            </li>
          ))}
        </ul>
      ) : (
        <Empty>
          <EmptyHeader>
            <EmptyMedia variant="icon">
              <ListIcon />
            </EmptyMedia>
            <EmptyTitle>{t($ => $.core.playlists.notInPlaylists)}</EmptyTitle>
            <EmptyDescription>{addToPlaylistHint}</EmptyDescription>
          </EmptyHeader>
          <EmptyContent>
            <Button variant="secondary" aria-haspopup="dialog" onClick={openAddToPlaylist}>
              <ListPlusIcon />
              {t($ => $.core.playlists.addToPlaylist)}
            </Button>
          </EmptyContent>
        </Empty>
      )}
      <AddToPlaylistDialog
        content={content}
        editable={editable}
        open={isAdding}
        onOpenChange={setIsAdding}
      />
    </section>
  );
}
