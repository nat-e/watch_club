import type {Content, Playlist} from '@watchclub/api';
import {useCurrentUser} from '@watchclub/core/accounts/current-user';
import {
  type HoldToggle,
  useContentPlaylistChecks,
  useNewPlaylistFormOptions,
} from '@watchclub/core/playlists/playlists';
import {useSharingLine} from '@watchclub/core/playlists/words';
import {useId} from 'react';
import {useTranslation} from 'react-i18next';
import {toast} from 'sonner';
import {useAppForm} from '@/components/forms/form';
import {PlaylistSummary} from '@/components/playlists/playlist-link';
import {Button} from '@/components/ui/button';
import {Checkbox} from '@/components/ui/checkbox';
import {
  Dialog,
  DialogClose,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from '@/components/ui/dialog';
import {Field, FieldError, FieldLabel} from '@/components/ui/field';
import {Input} from '@/components/ui/input';

/**
 * The dialog that puts a Content in Playlists, as in the Phoenix app: one checkbox for each of the
 * User's Playlists and the shared ones they can edit, which adds it or takes it out at once, then
 * a field that starts a new Playlist with it.
 */
export function AddToPlaylistDialog({
  content,
  open,
  onOpenChange,
}: {
  content: Content;
  open: boolean;
  onOpenChange: (open: boolean) => void;
}) {
  const {t} = useTranslation('core');
  // Out of the dialog's content, so that a change still reports its failure once the dialog closes
  const checks = useContentPlaylistChecks(content, message => {
    toast.error(message);
  });
  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent>
        <DialogHeader>
          <DialogTitle>
            {t($ => $.core.playlists.addContentToPlaylist, {title: content.title})}
          </DialogTitle>
          <DialogDescription>{t($ => $.core.playlists.addToPlaylistDescription)}</DialogDescription>
        </DialogHeader>
        {/* Scrolls on its own, so that the new Playlist's field stays in view. Only down: the
            checkboxes' wider hit area would scroll it sideways */}
        <ul className="-mx-2 flex max-h-[45svh] flex-col overflow-x-hidden overflow-y-auto">
          {checks.playlists.map(({playlist, check}) => (
            <li key={playlist.id}>
              <PlaylistCheckbox
                playlist={playlist}
                check={check}
                onToggle={() => {
                  checks.toggle(playlist.id);
                }}
              />
            </li>
          ))}
        </ul>
        <NewPlaylistField content={content} />
        <DialogFooter>
          <DialogClose render={<Button />}>{t($ => $.core.playlists.done)}</DialogClose>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

/**
 * A Playlist the User can edit, with who has it, and a checkbox ticked while it holds the Content,
 * which adds it or takes it out.
 */
function PlaylistCheckbox({
  playlist,
  check,
  onToggle,
}: {
  playlist: Playlist;
  check: HoldToggle;
  onToggle: () => void;
}) {
  const user = useCurrentUser();
  const sharingLine = useSharingLine();
  const id = useId();

  return (
    <label
      htmlFor={id}
      className="flex cursor-pointer items-center gap-related rounded-md p-2 transition-colors hover:bg-accent has-aria-disabled:cursor-progress has-data-checked:bg-selected"
    >
      {/* The dialog is on the raised surface: the tile goes a step darker */}
      <PlaylistSummary
        playlist={playlist}
        line={sharingLine(playlist, user.id)}
        tileClassName="bg-card"
      />
      <Checkbox
        id={id}
        checked={check.isOn}
        // Rather than disabled, which would take the focus away
        aria-disabled={check.isDisabled}
        onCheckedChange={onToggle}
      />
    </label>
  );
}

/** The field that names a new Playlist, then Create, which starts it with the Content. */
function NewPlaylistField({content}: {content: Content}) {
  const {t} = useTranslation('core');
  const inputId = useId();
  const errorId = useId();
  const form = useAppForm(
    useNewPlaylistFormOptions({
      content,
      onCreated: () => {
        // It shows ticked among the others, and the field empties for another one
      },
    }),
  );

  return (
    <form.AppForm>
      <form.Form className="flex flex-col gap-2">
        <form.Field name="name">
          {field => {
            const error = field.errors[0]?.message;
            return (
              <Field data-invalid={error !== undefined}>
                <FieldLabel htmlFor={inputId} className="sr-only">
                  {t($ => $.core.playlists.newPlaylist)}
                </FieldLabel>
                <div className="flex items-center gap-related">
                  <Input
                    id={inputId}
                    name={field.name}
                    value={field.value}
                    onChange={event => {
                      field.handleChange(event.target.value);
                    }}
                    onBlur={field.handleBlur}
                    placeholder={t($ => $.core.playlists.newPlaylist)}
                    autoComplete="off"
                    aria-invalid={error !== undefined}
                    aria-describedby={error === undefined ? undefined : errorId}
                    className="flex-1"
                  />
                  <form.SubmitButton variant="secondary">
                    {t($ => $.core.playlists.create)}
                  </form.SubmitButton>
                </div>
                <FieldError id={errorId}>{error}</FieldError>
              </Field>
            );
          }}
        </form.Field>
        <form.FormError />
      </form.Form>
    </form.AppForm>
  );
}
