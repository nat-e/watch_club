/**
 * The dialogs that name a Playlist, as in the Phoenix app: New playlist, which opens the Playlist
 * it creates, and Rename playlist.
 */
import {useNavigate} from '@tanstack/react-router';
import type {Playlist} from '@watchclub/api';
import {
  useNewPlaylistFormOptions,
  useRenamePlaylistFormOptions,
} from '@watchclub/core/playlists/playlists';
import {useTranslation} from 'react-i18next';
import {useAppForm} from '@/components/forms/form';
import {Button} from '@/components/ui/button';
import {
  Dialog,
  DialogClose,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from '@/components/ui/dialog';

/** The dialog that creates a private Playlist, then opens it. */
export function NewPlaylistDialog({
  open,
  onOpenChange,
}: {
  open: boolean;
  onOpenChange: (open: boolean) => void;
}) {
  const {t} = useTranslation('core');
  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent>
        <DialogHeader>
          <DialogTitle>{t($ => $.core.playlists.newPlaylist)}</DialogTitle>
          <DialogDescription>{t($ => $.core.playlists.privateUntilShared)}</DialogDescription>
        </DialogHeader>
        {/* In the dialog's content, so that each opening starts with an empty name */}
        <NewPlaylistForm
          onCreated={() => {
            onOpenChange(false);
          }}
        />
      </DialogContent>
    </Dialog>
  );
}

/** The form of New playlist: its name, then Create, which opens the new Playlist. */
function NewPlaylistForm({onCreated}: {onCreated: () => void}) {
  const {t} = useTranslation('core');
  const navigate = useNavigate();
  const form = useAppForm(
    useNewPlaylistFormOptions({
      onCreated: playlistId => {
        onCreated();
        void navigate({to: '/playlists/$id', params: {id: playlistId}});
      },
    }),
  );

  return (
    <form.AppForm>
      <form.Form className="flex flex-col gap-6">
        <form.Field name="name">
          {field => (
            <field.TextField
              label={t($ => $.core.playlists.name)}
              placeholder={t($ => $.core.playlists.namePlaceholder)}
              autoComplete="off"
              autoFocus
            />
          )}
        </form.Field>
        <form.FormError />
        <DialogFooter>
          <DialogClose render={<Button variant="secondary" />}>
            {t($ => $.core.controls.cancel)}
          </DialogClose>
          <form.SubmitButton>{t($ => $.core.playlists.create)}</form.SubmitButton>
        </DialogFooter>
      </form.Form>
    </form.AppForm>
  );
}

/** The dialog that renames a Playlist other than To Watch, whose name the apps give. */
export function RenamePlaylistDialog({
  playlist,
  open,
  onOpenChange,
}: {
  playlist: Playlist;
  open: boolean;
  onOpenChange: (open: boolean) => void;
}) {
  const {t} = useTranslation('core');
  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent>
        <DialogHeader>
          <DialogTitle>{t($ => $.core.playlists.renamePlaylist)}</DialogTitle>
        </DialogHeader>
        {/* In the dialog's content, so that each opening starts with the Playlist's name */}
        <RenamePlaylistForm
          playlist={playlist}
          onRenamed={() => {
            onOpenChange(false);
          }}
        />
      </DialogContent>
    </Dialog>
  );
}

/** The form of Rename playlist: its name, then Save. */
function RenamePlaylistForm({playlist, onRenamed}: {playlist: Playlist; onRenamed: () => void}) {
  const {t} = useTranslation(['web', 'core']);
  const form = useAppForm(useRenamePlaylistFormOptions(playlist, onRenamed));

  return (
    <form.AppForm>
      <form.Form className="flex flex-col gap-6">
        <form.Field name="name">
          {field => (
            <field.TextField
              label={t($ => $.core.playlists.name)}
              placeholder={t($ => $.core.playlists.namePlaceholder)}
              autoComplete="off"
              autoFocus
            />
          )}
        </form.Field>
        <form.FormError />
        <DialogFooter>
          <DialogClose render={<Button variant="secondary" />}>
            {t($ => $.core.controls.cancel)}
          </DialogClose>
          <form.SubmitButton requiresChange>{t($ => $.web.playlists.save)}</form.SubmitButton>
        </DialogFooter>
      </form.Form>
    </form.AppForm>
  );
}
