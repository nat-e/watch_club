/**
 * The words Playlists show, in both apps: a Playlist's name, what it holds, who has it, and the
 * sentences of its dialogs.
 */
import type * as api from '@watchclub/api';
import {useTranslation} from 'react-i18next';
import {useContentTypeNames} from '../contents/content';
import {useFormatList} from '../l10n';
import type {ShareChoice, UserShareChoice} from './playlists';

/**
 * Returns a Playlist's name: its own, or To Watch in the app's language, which the server leaves to
 * the apps. Every place that shows a Playlist's name goes through it.
 */
export function usePlaylistName(): (playlist: {name: string | null}) => string {
  const {t} = useTranslation('core');
  return playlist => playlist.name ?? t($ => $.core.playlists.toWatch);
}

/**
 * Returns how many Contents of each type a Playlist holds, such as "2 movies · 1 TV show", or
 * "Empty".
 */
export function useContentCounts(): (counts: readonly api.ContentTypeCount[]) => string {
  const {t} = useTranslation('core');
  const countOf = ({content_type: contentType, count}: api.ContentTypeCount): string => {
    switch (contentType) {
      case 'movie':
        return t($ => $.core.playlists.movieCount, {count});
      case 'tv_show':
        return t($ => $.core.playlists.tvShowCount, {count});
      case 'sports_event':
        return t($ => $.core.playlists.sportsEventCount, {count});
      case 'book':
        return t($ => $.core.playlists.bookCount, {count});
    }
  };
  return counts =>
    counts.length === 0
      ? t($ => $.core.playlists.empty)
      : counts.map(count => countOf(count)).join(' · ');
}

/**
 * Returns who has a Playlist, as Add to playlist says under its name: "Private", "Shared with lea
 * and vinz", or "vinz's playlist" for one shared with the User.
 */
export function useSharingLine(): (playlist: api.Playlist, currentUserId: string) => string {
  const {t} = useTranslation('core');
  const formatList = useFormatList();
  return (playlist, currentUserId) => {
    if (playlist.owner.id !== currentUserId) {
      return t($ => $.core.playlists.ownersPlaylist, {name: playlist.owner.username});
    }
    if (playlist.shared_with.length === 0) {
      return t($ => $.core.playlists.private);
    }
    const names = playlist.shared_with.map(share => share.user.username);
    return t($ => $.core.playlists.sharedWithNames, {names: formatList(names)});
  };
}

/** The Users a Playlist is shared with, as its header shows them. */
export interface SharedWith {
  /** The User last when it's shared with them, as in the Phoenix app */
  users: api.UserSummary[];
  /** Their names as a list, "you" for the User: "lea and you" */
  names: string;
}

/** Returns the Users a Playlist is shared with, for its header: none while it's private. */
export function useSharedWith(): (playlist: api.Playlist, currentUserId: string) => SharedWith {
  const {t} = useTranslation('core');
  const formatList = useFormatList();
  return (playlist, currentUserId) => {
    const users = playlist.shared_with
      .map(share => share.user)
      .sort(
        (first, second) => Number(first.id === currentUserId) - Number(second.id === currentUserId),
      );
    const names = formatList(
      users.map(user =>
        user.id === currentUserId ? t($ => $.core.conversations.you) : user.username,
      ),
    );
    return {users, names};
  };
}

/**
 * Returns the confirmation of Delete, which names who loses the Playlist too: "Delete Weekend? You
 * can't undo this. lea and vinz will lose it too."
 */
export function useDeleteConfirmation(): (playlist: api.Playlist) => string {
  const {t} = useTranslation('core');
  const formatList = useFormatList();
  const playlistName = usePlaylistName();
  return playlist => {
    const confirmation = t($ => $.core.playlists.deleteConfirmation, {
      playlist: playlistName(playlist),
    });
    if (playlist.shared_with.length === 0) {
      return confirmation;
    }
    const names = formatList(playlist.shared_with.map(share => share.user.username));
    return `${confirmation} ${t($ => $.core.playlists.willLoseIt, {count: playlist.shared_with.length, names})}`;
  };
}

/**
 * Returns who added a Content to a Playlist, as its row says once the Playlist is shared: "Added by
 * lea", or by a deleted User.
 */
export function useAddedBy(): (item: api.PlaylistItem) => string {
  const {t} = useTranslation('core');
  return ({added_by: addedBy}) =>
    addedBy === null
      ? t($ => $.core.playlists.addedByDeletedUser)
      : t($ => $.core.playlists.addedBy, {name: addedBy.username});
}

/**
 * Returns a function that writes the details a Playlist's row shows under a Content's title: its
 * year and its type.
 */
export function useFormatPlaylistContentDetails(): (content: api.PlaylistContent) => string {
  const contentTypeNames = useContentTypeNames();
  return content =>
    [content.release_date?.slice(0, 4), contentTypeNames[content.content_type]]
      .filter(detail => detail !== undefined)
      .join(' · ');
}

/**
 * Returns the words of an empty In playlists on a Content's page, which name its type in French:
 * "Add it to a playlist to find it again later, or share it with friends."
 */
export function useAddToPlaylistHint(contentType: api.ContentType): string {
  const {t} = useTranslation('core');
  switch (contentType) {
    case 'movie':
      return t($ => $.core.playlists.addToPlaylistHint, {context: 'movie'});
    case 'tv_show':
      return t($ => $.core.playlists.addToPlaylistHint, {context: 'tvShow'});
    case 'sports_event':
      return t($ => $.core.playlists.addToPlaylistHint, {context: 'sportsEvent'});
    case 'book':
      return t($ => $.core.playlists.addToPlaylistHint, {context: 'book'});
  }
}

/** A choice of Share, with its words. */
interface ShareOption {
  value: ShareChoice;
  label: string;
}

/** Returns the choices Share offers for each User: No access, Can view and Can edit. */
export function useShareOptions(): ShareOption[] {
  const {t} = useTranslation('core');
  return [
    {value: 'none', label: t($ => $.core.playlists.noAccess)},
    {value: 'view', label: t($ => $.core.playlists.canView)},
    {value: 'edit', label: t($ => $.core.playlists.canEdit)},
  ];
}

/**
 * Returns the words under Share's Users: who can edit and who can view, such as "lea can edit. vinz
 * and remy can view.", or that the Playlist stays private.
 */
export function useShareSummary(): (choices: readonly UserShareChoice[]) => string {
  const {t} = useTranslation('core');
  const formatList = useFormatList();
  return choices => {
    const namesOf = (access: api.PlaylistAccess) =>
      choices.filter(({choice}) => choice === access).map(({user}) => user.username);
    const editors = namesOf('edit');
    const viewers = namesOf('view');
    if (editors.length === 0 && viewers.length === 0) {
      return t($ => $.core.playlists.privateOnlyYou);
    }
    const sentences: string[] = [];
    if (editors.length > 0) {
      sentences.push(
        t($ => $.core.playlists.canEditNames, {count: editors.length, names: formatList(editors)}),
      );
    }
    if (viewers.length > 0) {
      sentences.push(
        t($ => $.core.playlists.canViewNames, {count: viewers.length, names: formatList(viewers)}),
      );
    }
    return sentences.join(' ');
  };
}
