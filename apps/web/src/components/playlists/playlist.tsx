import {useMutation} from '@tanstack/react-query';
import {Link, useNavigate} from '@tanstack/react-router';
import type {Playlist, PlaylistItem, UserSummary} from '@watchclub/api';
import {useCurrentUser} from '@watchclub/core/accounts/current-user';
import {
  deletePlaylistMutation,
  type PlaylistItems,
  removeFromPlaylistMutation,
  usePlaylist,
  usePlaylistItems,
} from '@watchclub/core/playlists/playlists';
import {
  useAddedBy,
  useContentCounts,
  useDeleteConfirmation,
  useFormatPlaylistContentDetails,
  usePlaylistName,
  useSharedWith,
} from '@watchclub/core/playlists/words';
import {useContentWatchedPercent} from '@watchclub/core/watch-progress/watch-progress';
import {
  ClapperboardIcon,
  EllipsisIcon,
  EllipsisVerticalIcon,
  ListMinusIcon,
  LockIcon,
  PencilIcon,
  PlusIcon,
  Trash2Icon,
  UserPlusIcon,
} from 'lucide-react';
import {type ReactNode, useId, useState} from 'react';
import {Trans, useTranslation} from 'react-i18next';
import {toast} from 'sonner';
import {UserAvatar, UserAvatars} from '@/components/accounts/user-avatar';
import {contentLink} from '@/components/contents/content-page';
import {Poster} from '@/components/contents/poster';
import {WatchedPercentBar} from '@/components/contents/watched-percent-bar';
import {DeleteDialog} from '@/components/delete-dialog';
import {LoadMore} from '@/components/load-more';
import {AddContentDialog} from '@/components/playlists/add-content-dialog';
import {RenamePlaylistDialog} from '@/components/playlists/playlist-name-dialogs';
import {ShareDialog} from '@/components/playlists/share-dialog';
import {PlayOrRequestButton} from '@/components/requests/play-or-request-button';
import {SomethingWentWrong} from '@/components/something-went-wrong';
import {Button} from '@/components/ui/button';
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu';
import {
  Empty,
  EmptyContent,
  EmptyDescription,
  EmptyHeader,
  EmptyMedia,
  EmptyTitle,
} from '@/components/ui/empty';
import {Skeleton} from '@/components/ui/skeleton';
import {Tooltip, TooltipContent, TooltipTrigger} from '@/components/ui/tooltip';

/** The dialogs an open Playlist opens, one at a time. */
type PlaylistDialog = 'add' | 'share' | 'rename' | 'delete';

/**
 * An open Playlist, as in the Phoenix app: its name, who has it and what it holds, with Add for the
 * Users who can edit it, and Share and its other actions for its owner. Then its Contents, the last
 * added first, which load more as the User scrolls.
 */
export function PlaylistView({playlistId}: {playlistId: string}) {
  const {t} = useTranslation('core');
  const {status, playlist, isOwner, canEdit, retry} = usePlaylist(playlistId);
  const items = usePlaylistItems(playlistId);
  const [openDialog, setOpenDialog] = useState<PlaylistDialog | null>(null);
  const headingId = useId();

  if (status === 'not_found') {
    return (
      <p role="alert" className="px-page pt-group text-muted-foreground @4xl/split-view:px-cluster">
        {t($ => $.core.playlists.notFound)}
      </p>
    );
  }
  if (status === 'failed') {
    return (
      <div className="flex flex-col items-start gap-2 p-6">
        <SomethingWentWrong />
        <Button variant="secondary" onClick={retry}>
          {t($ => $.core.controls.tryAgain)}
        </Button>
      </div>
    );
  }
  if (!playlist) {
    return null;
  }

  /** Returns the props of a dialog, which is open while `openDialog` names it. */
  function dialogProps(dialog: PlaylistDialog) {
    return {
      open: openDialog === dialog,
      onOpenChange: (isOpen: boolean) => {
        setOpenDialog(isOpen ? dialog : null);
      },
    };
  }

  return (
    // Scrolls on its own, beside the list. A container, so that the Playlist lays out by its own
    // width
    <div className="@container min-h-0 flex-1 overflow-y-auto [scrollbar-color:var(--color-accent)_transparent] [scrollbar-width:thin]">
      <section
        aria-labelledby={headingId}
        className="flex min-w-0 flex-col gap-cluster px-page pt-group pb-page-y @4xl/split-view:px-cluster"
      >
        <PlaylistHeader
          playlist={playlist}
          headingId={headingId}
          isOwner={isOwner}
          canEdit={canEdit}
          onOpenDialog={setOpenDialog}
        />
        <PlaylistContents
          playlist={playlist}
          items={items}
          canEdit={canEdit}
          onAdd={() => {
            setOpenDialog('add');
          }}
        />
        {canEdit && <AddContentDialog playlist={playlist} {...dialogProps('add')} />}
        {isOwner && (
          <>
            <ShareDialog playlist={playlist} {...dialogProps('share')} />
            {!playlist.is_to_watch && (
              <RenamePlaylistDialog playlist={playlist} {...dialogProps('rename')} />
            )}
            <DeletePlaylistDialog playlist={playlist} {...dialogProps('delete')} />
          </>
        )}
      </section>
    </div>
  );
}

/**
 * The Playlist's name, then who created it when it's shared with the User, whether it's private or
 * whom it's shared with, and what it holds. Beside it, Add, then its owner's Share and other
 * actions.
 */
function PlaylistHeader({
  playlist,
  headingId,
  isOwner,
  canEdit,
  onOpenDialog,
}: {
  playlist: Playlist;
  headingId: string;
  isOwner: boolean;
  canEdit: boolean;
  onOpenDialog: (dialog: PlaylistDialog) => void;
}) {
  const {t} = useTranslation('core');
  const user = useCurrentUser();
  const playlistName = usePlaylistName();
  const contentCounts = useContentCounts();
  const sharedWithUsers = useSharedWith();
  const name = playlistName(playlist);
  const {users: sharedWith, names: sharedWithNames} = sharedWithUsers(playlist, user.id);

  return (
    <header className="flex flex-col gap-group @3xl:flex-row @3xl:items-start @3xl:justify-between">
      <div className="flex min-w-0 flex-col gap-related">
        <h2
          id={headingId}
          className="font-heading text-2xl font-semibold break-words @3xl:text-3xl"
        >
          {name}
        </h2>
        <div className="flex flex-wrap items-center gap-x-group gap-y-related text-sm text-muted-foreground">
          {!isOwner && (
            <span>
              <Trans
                t={t}
                i18nKey={$ => $.core.playlists.createdBy}
                values={{name: playlist.owner.username}}
                components={{owner: <Person user={playlist.owner} />}}
              />
            </span>
          )}
          {sharedWith.length === 0 ? (
            <span className="inline-flex items-center gap-tight">
              <LockIcon aria-hidden="true" className="size-icon-sm text-subtle-foreground" />
              {t($ => $.core.playlists.private)}
            </span>
          ) : (
            <span className="inline-flex items-center gap-tight">
              {t($ => $.core.playlists.sharedWith)}
              <Tooltip>
                <TooltipTrigger
                  render={
                    <button type="button" aria-label={sharedWithNames} className="rounded-full" />
                  }
                >
                  <UserAvatars users={sharedWith} ring="ring-background" />
                </TooltipTrigger>
                <TooltipContent>{sharedWithNames}</TooltipContent>
              </Tooltip>
            </span>
          )}
          {playlist.content_counts.length > 0 && (
            <span>{contentCounts(playlist.content_counts)}</span>
          )}
        </div>
      </div>
      {canEdit && (
        <div className="flex shrink-0 gap-related">
          <Button
            variant="secondary"
            onClick={() => {
              onOpenDialog('add');
            }}
          >
            <PlusIcon />
            {t($ => $.core.playlists.add)}
          </Button>
          {isOwner && (
            <>
              <Button
                variant="secondary"
                onClick={() => {
                  onOpenDialog('share');
                }}
              >
                <UserPlusIcon />
                {t($ => $.core.playlists.share)}
              </Button>
              <PlaylistActions playlist={playlist} onOpenDialog={onOpenDialog} />
            </>
          )}
        </div>
      )}
    </header>
  );
}

/** A User in a sentence: their avatar, then their name, which `children` holds. */
function Person({user, children}: {user: UserSummary; children?: ReactNode}) {
  return (
    <span className="inline-flex items-center gap-tight align-middle">
      <UserAvatar user={user} size="sm" />
      <span className="font-semibold text-foreground">{children}</span>
    </span>
  );
}

/** The owner's menu of the Playlist: Rename, except for To Watch, and Delete. */
function PlaylistActions({
  playlist,
  onOpenDialog,
}: {
  playlist: Playlist;
  onOpenDialog: (dialog: PlaylistDialog) => void;
}) {
  const {t} = useTranslation('core');
  const playlistName = usePlaylistName();
  return (
    <DropdownMenu>
      <DropdownMenuTrigger
        render={
          <Button
            variant="secondary"
            size="icon"
            aria-label={t($ => $.core.playlists.actionsFor, {playlist: playlistName(playlist)})}
          />
        }
      >
        <EllipsisIcon />
      </DropdownMenuTrigger>
      <DropdownMenuContent align="end" className="w-auto">
        {!playlist.is_to_watch && (
          <>
            <DropdownMenuItem
              onClick={() => {
                onOpenDialog('rename');
              }}
            >
              <PencilIcon />
              {t($ => $.core.playlists.renamePlaylist)}
            </DropdownMenuItem>
            <DropdownMenuSeparator />
          </>
        )}
        <DropdownMenuItem
          variant="destructive"
          onClick={() => {
            onOpenDialog('delete');
          }}
        >
          <Trash2Icon />
          {t($ => $.core.playlists.deletePlaylist)}
        </DropdownMenuItem>
      </DropdownMenuContent>
    </DropdownMenu>
  );
}

/**
 * The confirmation of Delete, which names who loses the Playlist too. Once it's deleted, the list
 * shows without it.
 */
function DeletePlaylistDialog({
  playlist,
  open,
  onOpenChange,
}: {
  playlist: Playlist;
  open: boolean;
  onOpenChange: (open: boolean) => void;
}) {
  const {t} = useTranslation('core');
  const navigate = useNavigate();
  const deleteConfirmation = useDeleteConfirmation();
  const deletePlaylist = useMutation(deletePlaylistMutation);
  return (
    <DeleteDialog
      title={t($ => $.core.playlists.deletePlaylist)}
      confirmLabel={t($ => $.core.playlists.delete)}
      description={deleteConfirmation(playlist)}
      deletedMessage={t($ => $.core.playlists.deleted)}
      onDelete={async () => {
        await deletePlaylist.mutateAsync(playlist.id);
        await navigate({to: '/playlists'});
      }}
      open={open}
      onOpenChange={onOpenChange}
    />
  );
}

/**
 * The Playlist's Contents, the last added first, which load more as the end comes into view, or
 * what goes here while it holds none.
 */
function PlaylistContents({
  playlist,
  items,
  canEdit,
  onAdd,
}: {
  playlist: Playlist;
  items: PlaylistItems;
  canEdit: boolean;
  onAdd: () => void;
}) {
  const {t} = useTranslation('core');

  switch (items.status) {
    case 'loading':
      return (
        <div className="flex flex-col" aria-hidden="true">
          {[0, 1, 2].map(row => (
            <div key={row} className="flex items-start gap-group py-group">
              <Skeleton className="aspect-2/3 w-20 rounded-lg" />
              <span className="flex flex-1 flex-col gap-2 pt-1">
                <Skeleton className="h-4 w-1/2 rounded-full" />
                <Skeleton className="h-3 w-1/4 rounded-full" />
              </span>
            </div>
          ))}
        </div>
      );
    case 'not_found':
      return (
        <p role="alert" className="text-muted-foreground">
          {t($ => $.core.playlists.notFound)}
        </p>
      );
    case 'failed':
      return (
        <div className="flex flex-col items-start gap-2">
          <SomethingWentWrong />
          <Button variant="secondary" onClick={items.retry}>
            {t($ => $.core.controls.tryAgain)}
          </Button>
        </div>
      );
    case 'done':
      break;
  }

  if (items.items.length === 0) {
    return (
      <Empty>
        <EmptyHeader>
          <EmptyMedia variant="icon">
            <ClapperboardIcon />
          </EmptyMedia>
          <EmptyTitle>{t($ => $.core.playlists.nothingHereYet)}</EmptyTitle>
          <EmptyDescription>
            {canEdit
              ? t($ => $.core.playlists.emptyHint)
              : t($ => $.core.playlists.emptyHintOfOwner, {name: playlist.owner.username})}
          </EmptyDescription>
        </EmptyHeader>
        {canEdit && (
          <EmptyContent>
            <Button variant="secondary" onClick={onAdd}>
              <PlusIcon />
              {t($ => $.core.playlists.add)}
            </Button>
          </EmptyContent>
        )}
      </Empty>
    );
  }

  return (
    <div>
      <ul className="flex flex-col">
        {items.items.map(item => (
          <PlaylistItemRow key={item.id} playlist={playlist} item={item} canEdit={canEdit} />
        ))}
      </ul>
      {items.hasMore && <LoadMore loadMore={items.loadMore} loadedPages={items.loadedPages} />}
    </div>
  );
}

/**
 * A Content in the Playlist, as in the Phoenix app: its poster, with how far the User got, and its
 * title, which open its page, its year and type, its Play or Request button, and a menu to remove it
 * for the Users who can. Once the Playlist is shared, who added it, under the title.
 */
function PlaylistItemRow({
  playlist,
  item,
  canEdit,
}: {
  playlist: Playlist;
  item: PlaylistItem;
  canEdit: boolean;
}) {
  const formatContentDetails = useFormatPlaylistContentDetails();
  const addedBy = useAddedBy();
  const {content} = item;
  const watched = useContentWatchedPercent(content.id);
  const isShared = playlist.shared_with.length > 0;

  return (
    <li className="flex items-start gap-group py-group">
      <div className="relative shrink-0 overflow-hidden rounded-lg">
        {/* Out of the keyboard's way and screen readers': the title opens the same page */}
        <Link {...contentLink(content)} tabIndex={-1} aria-hidden="true">
          <Poster image={content.poster} width={80} className="w-20" />
        </Link>
        {watched && <WatchedPercentBar watched={watched} />}
      </div>
      <div className="flex min-w-0 flex-1 flex-col gap-related self-stretch">
        <div className="flex min-w-0 items-start gap-related">
          <div className="flex min-w-0 flex-1 flex-col">
            <Link
              {...contentLink(content)}
              className="line-clamp-2 text-lg font-semibold hover:underline"
            >
              {content.title}
            </Link>
            <span className="truncate text-sm text-muted-foreground">
              {formatContentDetails(content)}
            </span>
          </div>
          <PlayOrRequestButton content={content} size="icon" />
          {canEdit && <PlaylistItemMenu playlist={playlist} item={item} />}
        </div>
        {isShared && (
          <span className="mt-auto flex min-w-0 items-center gap-tight text-xs text-subtle-foreground">
            <UserAvatar user={item.added_by} size="sm" />
            <span className="truncate">{addedBy(item)}</span>
          </span>
        )}
      </div>
    </li>
  );
}

/** The menu of a Content in the Playlist, which removes it, and a toast says so. */
function PlaylistItemMenu({playlist, item}: {playlist: Playlist; item: PlaylistItem}) {
  const {t} = useTranslation('core');
  const playlistName = usePlaylistName();
  const remove = useMutation(removeFromPlaylistMutation);
  const name = playlistName(playlist);
  const {content} = item;

  // Awaited rather than through the mutation's callbacks: the row goes once the Playlist reloads
  async function removeContent() {
    try {
      await remove.mutateAsync({playlistId: playlist.id, contentId: content.id});
    } catch {
      toast.error(t($ => $.core.errors.somethingWentWrong));
      return;
    }
    toast.success(t($ => $.core.playlists.removed, {title: content.title, playlist: name}));
  }

  return (
    <DropdownMenu>
      <DropdownMenuTrigger
        render={
          <Button
            variant="ghost"
            size="icon"
            disabled={remove.isPending}
            aria-label={t($ => $.core.playlists.moreFor, {title: content.title})}
            className="shrink-0"
          />
        }
      >
        <EllipsisVerticalIcon />
      </DropdownMenuTrigger>
      <DropdownMenuContent align="end" className="w-auto">
        <DropdownMenuItem
          variant="destructive"
          onClick={() => {
            void removeContent();
          }}
        >
          <ListMinusIcon />
          {t($ => $.core.playlists.removeFrom, {playlist: name})}
        </DropdownMenuItem>
      </DropdownMenuContent>
    </DropdownMenu>
  );
}
