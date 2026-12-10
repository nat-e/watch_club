import {useQuery} from '@tanstack/react-query';
import type {Playlist, UserAccess} from '@watchclub/api';
import {
  playlistAccessQuery,
  type ShareChoice,
  useShareFormOptions,
  useShareSummary,
} from '@watchclub/core/playlists/playlists';
import {usePlaylistName} from '@watchclub/core/playlists/words';
import {LockIcon, UsersIcon} from 'lucide-react';
import {useTranslation} from 'react-i18next';
import {toast} from 'sonner';
import {UserAvatar} from '@/components/conversations/people';
import {useAppForm} from '@/components/forms/form';
import {SomethingWentWrong} from '@/components/something-went-wrong';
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
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from '@/components/ui/select';
import {Skeleton} from '@/components/ui/skeleton';

/** A choice of access in Share, with its name. */
interface AccessOption {
  value: ShareChoice;
  label: string;
}

/**
 * The dialog where the owner shares a Playlist, as in the Phoenix app: no access, View or Edit for
 * each other User, and who that lets see it, all saved at once.
 */
export function ShareDialog({
  playlist,
  open,
  onOpenChange,
}: {
  playlist: Playlist;
  open: boolean;
  onOpenChange: (open: boolean) => void;
}) {
  const {t} = useTranslation('core');
  const playlistName = usePlaylistName();
  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent className="sm:max-w-lg">
        <DialogHeader>
          <DialogTitle>
            {t($ => $.core.playlists.shareTitle, {playlist: playlistName(playlist)})}
          </DialogTitle>
          <DialogDescription>{t($ => $.core.playlists.shareDescription)}</DialogDescription>
        </DialogHeader>
        {/* In the dialog's content, so that each opening starts with the saved Playlist Access */}
        <ShareAccess
          playlistId={playlist.id}
          onShared={() => {
            onOpenChange(false);
          }}
        />
      </DialogContent>
    </Dialog>
  );
}

/** Every other User's Playlist Access, which the form starts with once it's loaded. */
function ShareAccess({playlistId, onShared}: {playlistId: string; onShared: () => void}) {
  const {t} = useTranslation('core');
  const accesses = useQuery(playlistAccessQuery(playlistId));

  if (accesses.data) {
    return <ShareForm playlistId={playlistId} accesses={accesses.data} onShared={onShared} />;
  }
  if (accesses.isError) {
    return (
      <div className="flex flex-col items-start gap-2">
        <SomethingWentWrong />
        <Button
          variant="secondary"
          onClick={() => {
            void accesses.refetch();
          }}
        >
          {t($ => $.core.controls.tryAgain)}
        </Button>
      </div>
    );
  }
  return (
    <div className="flex flex-col" aria-hidden="true">
      {[0, 1, 2].map(row => (
        <div key={row} className="flex items-center gap-related p-related">
          <Skeleton className="size-7 rounded-full" />
          <Skeleton className="h-3 w-1/3 rounded-full" />
        </div>
      ))}
    </div>
  );
}

/**
 * The form of Share: each other User, with a list to choose their access, then who that lets see
 * it, beside Save, which tells what changed.
 */
function ShareForm({
  playlistId,
  accesses,
  onShared,
}: {
  playlistId: string;
  accesses: readonly UserAccess[];
  onShared: () => void;
}) {
  const {t} = useTranslation(['web', 'core']);
  const shareSummary = useShareSummary();
  const form = useAppForm(
    useShareFormOptions(playlistId, accesses, confirmation => {
      toast.success(confirmation);
      onShared();
    }),
  );
  const accessOptions: AccessOption[] = [
    {value: 'none', label: t($ => $.core.playlists.noAccess)},
    {value: 'view', label: t($ => $.core.playlists.canView)},
    {value: 'edit', label: t($ => $.core.playlists.canEdit)},
  ];

  return (
    <form.AppForm>
      <form.Form className="flex flex-col gap-6">
        {accesses.length > 0 ? (
          // Scrolls on its own, so that Save stays in view
          <ul className="-mx-2 flex max-h-[45svh] flex-col overflow-y-auto">
            {accesses.map(({user}, index) => (
              <li key={user.id} className="flex items-center gap-related p-related">
                <UserAvatar user={user} />
                <span className="min-w-0 flex-1 truncate text-sm font-semibold">
                  {user.username}
                </span>
                <form.Field name={`choices[${index}].choice`}>
                  {field => (
                    <Select
                      items={accessOptions}
                      value={field.value}
                      onValueChange={choice => {
                        if (choice !== null) {
                          field.handleChange(choice);
                        }
                      }}
                    >
                      <SelectTrigger
                        aria-label={t($ => $.core.playlists.accessFor, {name: user.username})}
                        className="w-36 shrink-0"
                      >
                        <SelectValue />
                      </SelectTrigger>
                      {/* Below the field, rather than over it with the chosen option on the field */}
                      <SelectContent alignItemWithTrigger={false}>
                        {accessOptions.map(option => (
                          <SelectItem key={option.value} value={option.value}>
                            {option.label}
                          </SelectItem>
                        ))}
                      </SelectContent>
                    </Select>
                  )}
                </form.Field>
              </li>
            ))}
          </ul>
        ) : (
          <p className="text-sm text-muted-foreground">{t($ => $.core.playlists.nobodyElse)}</p>
        )}
        <form.FormError />
        <DialogFooter>
          <DialogClose render={<Button variant="secondary" />}>
            {t($ => $.core.controls.cancel)}
          </DialogClose>
          <form.SubmitButton>{t($ => $.web.playlists.save)}</form.SubmitButton>
          {/* In the footer, so it stays in view while the Users scroll: on top on phones, on the
              left on wider screens */}
          <form.Subscribe selector={state => state.values.choices}>
            {choices => {
              const isPrivate = choices.every(({choice}) => choice === 'none');
              const Icon = isPrivate ? LockIcon : UsersIcon;
              return (
                <p className="flex items-center gap-related text-sm text-muted-foreground sm:order-first sm:mr-auto">
                  <Icon
                    aria-hidden="true"
                    className="size-icon-sm shrink-0 text-subtle-foreground"
                  />
                  {shareSummary(choices)}
                </p>
              );
            }}
          </form.Subscribe>
        </DialogFooter>
      </form.Form>
    </form.AppForm>
  );
}
