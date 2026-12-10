/**
 * Playlists: Users keep Content in Playlists and share them with each other, as both apps show
 * them: the Playlists screen, an open Playlist and its dialogs, and the Playlists on a Content's
 * page.
 *
 * There are no live updates: screens fetch again when they open and when the app comes back to the
 * foreground, each change reloads what it changes, and the count of Shared Unseen Playlists
 * reloads every minute.
 */
import {formOptions} from '@tanstack/react-form';
import {
  infiniteQueryOptions,
  mutationOptions,
  type QueryClient,
  queryOptions,
  useInfiniteQuery,
  useMutation,
  useQueries,
  useQuery,
} from '@tanstack/react-query';
import * as api from '@watchclub/api';
import {useCallback, useState} from 'react';
import {useTranslation} from 'react-i18next';
import {useCurrentUser} from '../accounts/current-user';
import {contentQuery} from '../contents/content';

/** The most characters a Playlist's name has, without the spaces around it */
const PLAYLIST_NAME_MAX_LENGTH = 30;

/** The time after which the count of Shared Unseen Playlists reloads, in milliseconds */
const UNSEEN_COUNT_REFRESH_INTERVAL_MS = 60_000;

/** The most search results one question about which a Playlist holds asks about: a page of them */
const HELD_QUESTION_SIZE = 20;

/** The item the first page of a Playlist starts after: none */
const FIRST_PAGE_AFTER: string | null = null;

/**
 * The query of the User's Playlists: those they own, the oldest first, then those shared with them,
 * the last shared first. An open Playlist's header comes from it too.
 */
export const myPlaylistsQuery = queryOptions(api.listMyPlaylistsOptions());

/**
 * The query of the number of the User's Shared Unseen Playlists, which the link to Playlists shows.
 * It reloads every minute, so that the link shows a Playlist shared while the User looks at another
 * screen.
 */
export const sharedUnseenCountQuery = queryOptions({
  ...api.countSharedUnseenPlaylistsOptions(),
  refetchInterval: UNSEEN_COUNT_REFRESH_INTERVAL_MS,
});

/** Returns whether the User owns the Playlist, which lets them rename, share and delete it. */
function ownsPlaylist(playlist: api.Playlist, userId: string): boolean {
  return playlist.owner.id === userId;
}

/**
 * Returns whether the User can add Content to the Playlist and remove it: as its owner, or with
 * Edit access.
 */
function canEditPlaylist(playlist: api.Playlist, userId: string): boolean {
  return (
    ownsPlaylist(playlist, userId) ||
    playlist.shared_with.some(share => share.user.id === userId && share.access === 'edit')
  );
}

/** Returns everyone who has the Playlist besides the User: its owner, then those it's shared with. */
export function othersWithPlaylist(playlist: api.Playlist, userId: string): api.UserSummary[] {
  return [playlist.owner, ...playlist.shared_with.map(share => share.user)].filter(
    user => user.id !== userId,
  );
}

/** The User's Playlists, as the Playlists screen shows them. */
export interface PlaylistsScreen {
  /** The progress of loading them: they load when the screen opens */
  status: 'loading' | 'failed' | 'done';
  /** Those the User owns, the oldest first */
  owned: api.Playlist[];
  /** Those shared with the User, the last shared first */
  shared: api.Playlist[];
  /** Loads them again, after they failed */
  retry: () => void;
}

/**
 * Returns the User's Playlists. The Shared Unseen ones stay so while the User looks at them, as
 * the count beside the link: `markPlaylistsSeen` saves that they saw them once they leave.
 */
export function useMyPlaylists(): PlaylistsScreen {
  const myPlaylists = useQuery(myPlaylistsQuery);
  return {
    status: myPlaylists.data ? 'done' : myPlaylists.isError ? 'failed' : 'loading',
    owned: myPlaylists.data?.owned ?? [],
    shared: myPlaylists.data?.shared ?? [],
    retry: () => {
      void myPlaylists.refetch();
    },
  };
}

/** An open Playlist, as its screen's header shows it. */
export interface PlaylistScreen {
  /**
   * The progress of loading it: `not_found` when the User has no such Playlist, such as one deleted
   * or no longer shared with them
   */
  status: 'loading' | 'failed' | 'not_found' | 'done';
  playlist?: api.Playlist;
  /** Whether the User owns it, which lets them rename, share and delete it */
  isOwner: boolean;
  /** Whether the User can add Content to it and remove it */
  canEdit: boolean;
  /** Loads it again, after it failed */
  retry: () => void;
}

/** Returns the open Playlist, from the User's Playlists. */
export function usePlaylist(playlistId: string): PlaylistScreen {
  const user = useCurrentUser();
  const myPlaylists = useMyPlaylists();
  const playlist = [...myPlaylists.owned, ...myPlaylists.shared].find(
    candidate => candidate.id === playlistId,
  );
  let status: PlaylistScreen['status'] = myPlaylists.status;
  if (myPlaylists.status === 'done' && !playlist) {
    status = 'not_found';
  }
  return {
    status,
    playlist,
    isOwner: playlist !== undefined && ownsPlaylist(playlist, user.id),
    canEdit: playlist !== undefined && canEditPlaylist(playlist, user.id),
    retry: myPlaylists.retry,
  };
}

/** Returns the query of a Playlist's Contents, the last added first, loaded 40 at a time. */
export function playlistItemsQuery(playlistId: string) {
  // biome-ignore lint/style/useNamingConvention: the API's path parameters are snake_case
  const options: api.Options<api.ListPlaylistItemsData> = {path: {playlist_id: playlistId}};
  return infiniteQueryOptions({
    queryKey: api.listPlaylistItemsInfiniteQueryKey(options),
    queryFn: async ({pageParam, signal}) => {
      const {data} = await api.listPlaylistItems({
        ...options,
        query: {after: pageParam ?? undefined},
        signal,
        throwOnError: true,
      });
      return data;
    },
    initialPageParam: FIRST_PAGE_AFTER,
    getNextPageParam: lastPage => lastPage.next_after,
    select: data => ({
      items: data.pages.flatMap(page => page.items),
      pages: data.pages.length,
    }),
  });
}

/** A Playlist's Contents, as its screen draws them. */
export interface PlaylistItems {
  /** The progress of loading the first page: `not_found` once the Playlist is gone for the User */
  status: 'loading' | 'failed' | 'not_found' | 'done';
  /** The Contents of the pages loaded so far, the last added first */
  items: api.PlaylistItem[];
  /** Whether more pages are left to load */
  hasMore: boolean;
  /**
   * The number of pages loaded so far. Screens that load pages while the end of the list is in view
   * watch it to load the next one
   */
  loadedPages: number;
  /** Loads the next page, unless one is loading. The same function on every render */
  loadMore: () => void;
  /** Loads the first page again, after it failed */
  retry: () => void;
}

/** Returns the Playlist's Contents, which load more as the User scrolls. */
export function usePlaylistItems(playlistId: string): PlaylistItems {
  const items = useInfiniteQuery(playlistItemsQuery(playlistId));
  const {fetchNextPage} = items;
  // Leaves a page that's loading as it is, rather than loading it again
  const loadMore = useCallback(() => {
    void fetchNextPage({cancelRefetch: false});
  }, [fetchNextPage]);
  let status: PlaylistItems['status'] = 'loading';
  if (items.data) {
    status = 'done';
  } else if (api.hasCode(items.error, 'not_found')) {
    status = 'not_found';
  } else if (items.isError) {
    status = 'failed';
  }
  return {
    status,
    items: items.data?.items ?? [],
    hasMore: items.hasNextPage,
    loadedPages: items.data?.pages ?? 0,
    loadMore,
    retry: () => {
      void items.refetch();
    },
  };
}

/** Returns the query of which of the search results the Playlist holds, with their IDs in WatchClub. */
function heldContentsQuery(playlistId: string, results: readonly api.ExternalContentId[]) {
  return queryOptions(
    api.listHeldContentsOptions({
      // biome-ignore lint/style/useNamingConvention: the API's path parameters are snake_case
      path: {playlist_id: playlistId},
      query: {ids: results.map(result => `${result.content_type}:${result.external_id}`)},
    }),
  );
}

/**
 * Returns whether the Playlist holds each search result: its ID in WatchClub when it does, which
 * removing it takes, null when it doesn't, and undefined until that's known. It asks about 20
 * results at a time, so the results it knows stay known while more results load.
 */
function useHeldContents(
  playlistId: string,
  results: readonly api.ExternalContentId[],
): (result: api.ExternalContentId) => string | null | undefined {
  const questions: api.ExternalContentId[][] = [];
  for (let start = 0; start < results.length; start += HELD_QUESTION_SIZE) {
    questions.push(results.slice(start, start + HELD_QUESTION_SIZE));
  }
  const answers = useQueries({
    queries: questions.map(question => heldContentsQuery(playlistId, question)),
  });

  const known = new Map<string, string | null>();
  questions.forEach((question, index) => {
    const held = answers[index]?.data;
    if (held === undefined) {
      return;
    }
    for (const result of question) {
      known.set(heldKey(result), null);
    }
    for (const content of held) {
      known.set(heldKey(content), content.content_id);
    }
  });
  return result => known.get(heldKey(result));
}

/** Returns the key of a Content in `useHeldContents`, by its External Content ID. */
function heldKey(content: api.ExternalContentId): string {
  return `${content.content_type}/${content.external_id}`;
}

/** Returns the query of the IDs of the User's Playlists that hold the Content. */
function contentPlaylistsQuery(contentId: string) {
  // biome-ignore lint/style/useNamingConvention: the API's path parameters are snake_case
  return queryOptions(api.listPlaylistsHoldingContentOptions({path: {content_id: contentId}}));
}

/** The User's Playlists that hold a Content, as its page shows them. */
export interface ContentPlaylists {
  /**
   * Whether they're still loading, which In playlists waits for, rather than saying that none holds
   * the Content
   */
  isLoading: boolean;
  /** The User's Playlists that hold the Content, theirs first */
  holding: api.Playlist[];
}

/** Returns the User's Playlists that hold the Content, from their Playlists. */
export function useContentPlaylists(contentId: string): ContentPlaylists {
  const {isLoading, holding} = useContentPlaylistFacts(contentId);
  return {isLoading, holding};
}

/** What the User's Playlists have to do with a Content. */
interface ContentPlaylistFacts extends ContentPlaylists {
  /** The Playlists the User can add it to: theirs, then the shared ones they can Edit */
  editable: api.Playlist[];
  /** The IDs of the User's Playlists that hold it */
  holdingIds: readonly string[];
}

/** Returns what the User's Playlists have to do with the Content. */
function useContentPlaylistFacts(contentId: string): ContentPlaylistFacts {
  const user = useCurrentUser();
  const {status, owned, shared} = useMyPlaylists();
  const {data: holdingIds = [], isPending} = useQuery(contentPlaylistsQuery(contentId));
  const visible = [...owned, ...shared];
  return {
    isLoading: status === 'loading' || isPending,
    holding: visible.filter(playlist => holdingIds.includes(playlist.id)),
    editable: visible.filter(playlist => canEditPlaylist(playlist, user.id)),
    holdingIds,
  };
}

/** A Playlist's checkbox in Add to playlist, or a search result's toggle in a Playlist's Add. */
export interface HoldToggle {
  /** Whether the Playlist holds the Content, or will once the change in progress saves */
  isOn: boolean;
  /**
   * Whether it can't change now: while a change saves, as one change saves at a time, or until
   * whether the Playlist holds the Content is known
   */
  isDisabled: boolean;
}

/** The checkboxes of Add to playlist, on a Content's page. */
export interface ContentPlaylistChecks {
  /**
   * The Playlists the User can add the Content to, theirs first, then the shared ones they can
   * Edit, each with its checkbox
   */
  playlists: PlaylistCheck[];
  /** Adds the Content to the Playlist, or removes it while the Playlist holds it */
  toggle: (playlistId: string) => void;
}

/** A Playlist in Add to playlist, and its checkbox. */
export interface PlaylistCheck {
  playlist: api.Playlist;
  check: HoldToggle;
}

/** A Content as Add to playlist names it, with its ID in WatchClub. */
export interface ContentToCheck extends api.ExternalContentId {
  id: string;
  title: string;
}

/**
 * Returns the checkboxes of Add to playlist on the Content's page. `onFailed` gets the words of a
 * change that failed, for a toast.
 */
export function useContentPlaylistChecks(
  content: ContentToCheck,
  onFailed: (message: string) => void,
): ContentPlaylistChecks {
  const {isLoading, editable, holdingIds} = useContentPlaylistFacts(content.id);
  const holdChange = useHoldChange(onFailed);
  const heldContentId = (playlistId: string): string | null | undefined => {
    if (isLoading) {
      return undefined;
    }
    return holdingIds.includes(playlistId) ? content.id : null;
  };
  return {
    playlists: editable.map(playlist => ({
      playlist,
      check: holdChange.stateOf(playlist.id, content, heldContentId(playlist.id)),
    })),
    toggle: playlistId => {
      holdChange.toggle(playlistId, content, heldContentId(playlistId));
    },
  };
}

/** The search results of a Playlist's Add, as toggles that add or remove their Content. */
export interface SearchResultToggles {
  /** Returns the toggle of a search result */
  toggleOf: (result: api.SearchResult) => HoldToggle;
  /**
   * Adds the result's Content to the Playlist, after saving it as opening its page does, or removes
   * it while the Playlist holds it
   */
  toggle: (result: api.SearchResult) => void;
}

/**
 * Returns the toggles of the search results in the Playlist's Add. `onFailed` gets the words of a
 * change that failed, for a toast.
 */
export function useSearchResultToggles(
  playlistId: string,
  results: readonly api.SearchResult[],
  onFailed: (message: string) => void,
): SearchResultToggles {
  const heldContentId = useHeldContents(playlistId, results);
  const holdChange = useHoldChange(onFailed);
  return {
    toggleOf: result => holdChange.stateOf(playlistId, result, heldContentId(result)),
    toggle: result => {
      holdChange.toggle(playlistId, result, heldContentId(result));
    },
  };
}

/** A change of whether a Playlist holds a Content, while it saves. */
interface HoldChange {
  playlistId: string;
  /** The Content's `heldKey` */
  contentKey: string;
  /** Whether it adds the Content, rather than removing it */
  adds: boolean;
}

/** A Content that a toggle adds to a Playlist or removes, by its External Content ID. */
interface ContentToHold extends api.ExternalContentId {
  title: string;
}

/** The changes of whether Playlists hold Contents, which the checkboxes and toggles make. */
interface HoldChanges {
  /**
   * Returns a toggle's state, from the ID of its Content while the Playlist holds it, null while it
   * doesn't, or undefined until that's known
   */
  stateOf: (
    playlistId: string,
    content: ContentToHold,
    heldContentId?: string | null,
  ) => HoldToggle;
  /** Adds the Content to the Playlist, or removes it, unless the toggle is disabled */
  toggle: (playlistId: string, content: ContentToHold, heldContentId?: string | null) => void;
}

/** Returns how toggles change whether Playlists hold Contents, one change at a time. */
function useHoldChange(onFailed: (message: string) => void): HoldChanges {
  const {t} = useTranslation('core');
  const add = useMutation(addToPlaylistMutation);
  const remove = useMutation(removeFromPlaylistMutation);
  const [change, setChange] = useState<HoldChange>();
  const clearChange = () => {
    setChange(undefined);
  };

  const stateOf: HoldChanges['stateOf'] = (playlistId, content, heldContentId) => {
    const isChanging = change?.playlistId === playlistId && change.contentKey === heldKey(content);
    return {
      isOn: isChanging ? change.adds : heldContentId !== null && heldContentId !== undefined,
      isDisabled: change !== undefined || heldContentId === undefined,
    };
  };

  return {
    stateOf,
    toggle: (playlistId, content, heldContentId) => {
      if (stateOf(playlistId, content, heldContentId).isDisabled) {
        return;
      }
      const contentKey = heldKey(content);
      if (heldContentId !== null && heldContentId !== undefined) {
        setChange({playlistId, contentKey, adds: false});
        remove.mutate(
          {playlistId, contentId: heldContentId},
          {
            onError: () => {
              onFailed(t($ => $.core.errors.somethingWentWrong));
            },
            onSettled: clearChange,
          },
        );
        return;
      }
      setChange({playlistId, contentKey, adds: true});
      // Without its title, which the API doesn't take
      const externalContentId: api.ExternalContentId = {
        // biome-ignore-start lint/style/useNamingConvention: the API's fields are snake_case
        content_type: content.content_type,
        external_id: content.external_id,
        // biome-ignore-end lint/style/useNamingConvention: the API's fields are snake_case
      };
      add.mutate(
        {playlistId, content: externalContentId},
        {
          onError: () => {
            onFailed(t($ => $.core.playlists.addFailed, {title: content.title}));
          },
          onSettled: clearChange,
        },
      );
    },
  };
}

/** The mutation that adds a Content to a Playlist, then reloads what shows it. */
export const addToPlaylistMutation = mutationOptions({
  mutationFn: async (
    {playlistId, content}: {playlistId: string; content: api.ExternalContentId},
    {client},
  ) => await addContent(client, playlistId, content),
  onSuccess: async (contentId, {playlistId}, _onMutateResult, {client}) => {
    await reloadPlaylist(client, playlistId, contentId);
  },
});

/**
 * Adds the Content to the Playlist, after saving it as opening its page does, which a search
 * result nobody opened yet needs, and returns its ID in WatchClub.
 */
async function addContent(
  queryClient: QueryClient,
  playlistId: string,
  content: api.ExternalContentId,
): Promise<string> {
  const saved = await queryClient.ensureQueryData(contentQuery(content));
  await api.addToPlaylist({
    // biome-ignore lint/style/useNamingConvention: the API's path parameters are snake_case
    path: {playlist_id: playlistId, content_id: saved.id},
    throwOnError: true,
  });
  return saved.id;
}

/** The mutation that removes a Content from a Playlist, then reloads what showed it there. */
export const removeFromPlaylistMutation = mutationOptions({
  mutationFn: async ({playlistId, contentId}: {playlistId: string; contentId: string}) => {
    await api.removeFromPlaylist({
      // biome-ignore lint/style/useNamingConvention: the API's path parameters are snake_case
      path: {playlist_id: playlistId, content_id: contentId},
      throwOnError: true,
    });
  },
  onSuccess: async (_result, {playlistId, contentId}, _onMutateResult, {client}) => {
    await reloadPlaylist(client, playlistId, contentId);
  },
});

/**
 * Reloads what shows a Playlist's Contents after one came or went: its pages, the User's Playlists,
 * with their counts and posters, the Playlists holding the Content, and the search results it holds.
 */
async function reloadPlaylist(
  queryClient: QueryClient,
  playlistId: string,
  contentId: string,
): Promise<void> {
  await Promise.all([
    queryClient.invalidateQueries({queryKey: playlistItemsQuery(playlistId).queryKey}),
    queryClient.invalidateQueries({queryKey: myPlaylistsQuery.queryKey}),
    queryClient.invalidateQueries({queryKey: contentPlaylistsQuery(contentId).queryKey}),
    // A key of only the Playlist matches its queries of every search
    queryClient.invalidateQueries({
      // biome-ignore lint/style/useNamingConvention: the API's path parameters are snake_case
      queryKey: api.listHeldContentsQueryKey({path: {playlist_id: playlistId}}),
    }),
  ]);
}

/** The mutation that deletes a Playlist, then reloads the User's Playlists. */
export const deletePlaylistMutation = mutationOptions({
  mutationFn: async (playlistId: string) => {
    // biome-ignore lint/style/useNamingConvention: the API's path parameters are snake_case
    await api.deletePlaylist({path: {playlist_id: playlistId}, throwOnError: true});
  },
  onSuccess: async (_result, playlistId, _onMutateResult, {client}) => {
    client.removeQueries({queryKey: playlistItemsQuery(playlistId).queryKey});
    await client.invalidateQueries({queryKey: myPlaylistsQuery.queryKey});
  },
});

/** The values of the form that names a Playlist. */
interface PlaylistNameValues {
  name: string;
}

/**
 * Returns the options of the form that creates a Playlist, for each app's `useAppForm`. Given a
 * Content, as New playlist in Add to playlist, it adds the Content to it too. Once it's created,
 * which reloads the User's Playlists, `onCreated` gets its ID, and the form empties.
 */
export function useNewPlaylistFormOptions({
  content,
  onCreated,
}: {
  content?: api.ExternalContentId;
  onCreated: (playlistId: string) => void;
}) {
  const nameRules = usePlaylistNameRules();
  const create = useMutation(newPlaylistMutation);
  const defaultValues: PlaylistNameValues = {name: ''};
  return formOptions({
    defaultValues,
    validators: [
      {
        // On submit only, as the name starts empty
        triggers: [],
        run: ({value, createErrorMap}) => {
          const errors = createErrorMap();
          errors.fields.name = nameRules.check(value.name);
          return errors;
        },
      },
    ],
    onSubmit: async ({value, formApi, createValidationError}) => {
      let playlistId: string;
      try {
        playlistId = await create.mutateAsync({name: value.name, content});
      } catch (error) {
        return createValidationError(nameRules.errorOf(error));
      }
      formApi.reset();
      onCreated(playlistId);
      return null;
    },
  });
}

/**
 * The mutation that creates a Playlist, then adds the Content to it when given, and reloads the
 * User's Playlists, and the Playlists that hold the Content.
 */
const newPlaylistMutation = mutationOptions({
  mutationFn: async (
    {name, content}: {name: string; content?: api.ExternalContentId},
    {client},
  ) => {
    const {data} = await api.createPlaylist({body: {name}, throwOnError: true});
    if (content) {
      const contentId = await addContent(client, data.id, content);
      await client.invalidateQueries({queryKey: contentPlaylistsQuery(contentId).queryKey});
    }
    return data.id;
  },
  // Also when adding the Content failed, which leaves the new Playlist, empty
  onSettled: async (_playlistId, _error, _variables, _onMutateResult, {client}) => {
    await client.invalidateQueries({queryKey: myPlaylistsQuery.queryKey});
  },
});

/**
 * Returns the options of the form that renames the Playlist, for each app's `useAppForm`. Once it's
 * renamed, which reloads the User's Playlists, `onRenamed` runs.
 */
export function useRenamePlaylistFormOptions(playlist: api.Playlist, onRenamed: () => void) {
  const nameRules = usePlaylistNameRules();
  const rename = useMutation(renameMutation);
  const defaultValues: PlaylistNameValues = {name: playlist.name ?? ''};
  return formOptions({
    defaultValues,
    validators: [
      {
        triggers: [],
        run: ({value, createErrorMap}) => {
          const errors = createErrorMap();
          errors.fields.name = nameRules.check(value.name);
          return errors;
        },
      },
    ],
    onSubmit: async ({value, createValidationError}) => {
      try {
        await rename.mutateAsync({playlistId: playlist.id, name: value.name});
      } catch (error) {
        return createValidationError(nameRules.errorOf(error));
      }
      onRenamed();
      return null;
    },
  });
}

/** The mutation that renames a Playlist, then reloads the User's Playlists. */
const renameMutation = mutationOptions({
  mutationFn: async ({playlistId, name}: {playlistId: string; name: string}) => {
    await api.renamePlaylist({
      // biome-ignore lint/style/useNamingConvention: the API's path parameters are snake_case
      path: {playlist_id: playlistId},
      body: {name},
      throwOnError: true,
    });
  },
  onSuccess: async (_result, _variables, _onMutateResult, {client}) => {
    await client.invalidateQueries({queryKey: myPlaylistsQuery.queryKey});
  },
});

/** The rules of a Playlist's name, as the forms that name one report them. */
interface PlaylistNameRules {
  /** Returns why the name breaks the rules, or undefined when it follows them */
  check: (name: string) => string | undefined;
  /** Returns the error of a request that failed: the name's, or else the generic one */
  errorOf: (error: unknown) => string | {fields: {name: string}};
}

/** Returns the rules of a Playlist's name, which the server checks too. */
function usePlaylistNameRules(): PlaylistNameRules {
  const {t} = useTranslation('core');
  const nameEmpty = t($ => $.core.playlists.nameEmpty);
  const nameTooLong = t($ => $.core.playlists.nameTooLong, {max: PLAYLIST_NAME_MAX_LENGTH});
  return {
    check: name => {
      const trimmed = name.trim();
      if (trimmed === '') {
        return nameEmpty;
      }
      // In characters, as the server counts them, rather than UTF-16 units
      return [...trimmed].length > PLAYLIST_NAME_MAX_LENGTH ? nameTooLong : undefined;
    },
    errorOf: error => {
      if (api.hasCode(error, 'name_empty')) {
        return {fields: {name: nameEmpty}};
      }
      if (api.hasCode(error, 'name_too_long')) {
        return {fields: {name: nameTooLong}};
      }
      return t($ => $.core.errors.somethingWentWrong);
    },
  };
}

/** Returns the query of every other User, with their Playlist Access, which Share shows its owner. */
export function playlistAccessQuery(playlistId: string) {
  // biome-ignore lint/style/useNamingConvention: the API's path parameters are snake_case
  return queryOptions(api.listPlaylistAccessOptions({path: {playlist_id: playlistId}}));
}

/** What Share gives a User: no access, or a Playlist Access. */
export type ShareChoice = 'none' | api.PlaylistAccess;

/** A User in Share, and what it gives them. */
export interface UserShareChoice {
  user: api.UserSummary;
  choice: ShareChoice;
}

/** The values of the Share form: every other User, in the order Share lists them. */
interface ShareValues {
  choices: UserShareChoice[];
}

/**
 * Returns the options of the form that shares the Playlist, for each app's `useAppForm`, which
 * starts with each User's Playlist Access. Once it's saved, which reloads the User's Playlists,
 * `onShared` gets the words that say what changed.
 */
export function useShareFormOptions(
  playlistId: string,
  accesses: readonly api.UserAccess[],
  onShared: (confirmation: string) => void,
) {
  const {t} = useTranslation('core');
  const share = useMutation(shareMutation);
  const defaultValues: ShareValues = {
    choices: accesses.map(({user, access}) => ({user, choice: access ?? 'none'})),
  };
  return formOptions({
    defaultValues,
    onSubmit: async ({value, createValidationError}) => {
      const shares: api.Share[] = value.choices.flatMap(({user, choice}) =>
        // biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
        choice === 'none' ? [] : [{user_id: user.id, access: choice}],
      );
      try {
        await share.mutateAsync({playlistId, shares});
      } catch {
        return createValidationError(t($ => $.core.errors.somethingWentWrong));
      }
      onShared(
        shares.length === 0
          ? t($ => $.core.playlists.madePrivate)
          : t($ => $.core.playlists.shared),
      );
      return null;
    },
  });
}

/** The mutation that shares a Playlist, then reloads the User's Playlists and Share. */
const shareMutation = mutationOptions({
  mutationFn: async ({playlistId, shares}: {playlistId: string; shares: api.Share[]}) => {
    await api.sharePlaylist({
      // biome-ignore lint/style/useNamingConvention: the API's path parameters are snake_case
      path: {playlist_id: playlistId},
      body: shares,
      throwOnError: true,
    });
  },
  onSuccess: async (_result, {playlistId}, _onMutateResult, {client}) => {
    await Promise.all([
      client.invalidateQueries({queryKey: myPlaylistsQuery.queryKey}),
      client.invalidateQueries({queryKey: playlistAccessQuery(playlistId).queryKey}),
    ]);
  },
});

/**
 * Saves that the User saw the Playlists shared with them, when they leave Playlists, so that the
 * count beside its link and the New badges clear together. Does nothing when Playlists showed none,
 * and leaves them Shared Unseen when saving fails.
 */
export async function markPlaylistsSeen(queryClient: QueryClient): Promise<void> {
  const shown = queryClient.getQueryData(myPlaylistsQuery.queryKey);
  const hasUnseen = shown?.shared.some(playlist => playlist.is_shared_unseen) ?? false;
  if (!hasUnseen) {
    return;
  }

  const {error} = await api.markSharedPlaylistsSeen();
  if (error) {
    return;
  }
  queryClient.setQueryData(myPlaylistsQuery.queryKey, cached =>
    cached === undefined
      ? cached
      : {
          ...cached,
          // biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
          shared: cached.shared.map(playlist => ({...playlist, is_shared_unseen: false})),
        },
  );
  await queryClient.invalidateQueries({queryKey: sharedUnseenCountQuery.queryKey});
}

/**
 * Reloads the User's Playlists, and the Contents of those that loaded, as when Playlists comes back
 * into view in the mobile app, whose tabs stay loaded rather than opening again.
 */
export async function reloadPlaylists(queryClient: QueryClient): Promise<void> {
  await Promise.all([
    queryClient.invalidateQueries({queryKey: myPlaylistsQuery.queryKey}),
    // A key of only the operation matches its queries of every Playlist
    queryClient.invalidateQueries({queryKey: [{_id: 'listPlaylistItems'}]}),
  ]);
}
