import addIcon from '@expo/material-symbols/add.xml';
import moreIcon from '@expo/material-symbols/more_vert.xml';
import {Button} from '@expo/ui';
import {useMutation} from '@tanstack/react-query';
import type {Playlist, PlaylistItem} from '@watchclub/api';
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
import {router, Stack} from 'expo-router';
import {SymbolView} from 'expo-symbols';
import type {ReactNode} from 'react';
import {Trans, useTranslation} from 'react-i18next';
import {ActivityIndicator, Alert, Platform, Pressable, Text, View} from 'react-native';
// Not React Native's list: on Android, swipeable rows stop its scrolling when the finger drifts
// sideways, see https://github.com/software-mansion/react-native-gesture-handler/issues/4670
import {FlatList} from 'react-native-gesture-handler';
import ReanimatedSwipeable from 'react-native-gesture-handler/ReanimatedSwipeable';
import {toast} from 'sonner-native';
import {useCSSVariable} from 'uniwind';
import {UserAvatar, UserAvatars} from '@/components/accounts/user-avatar';
import {openContentScreen} from '@/components/contents/content-screen';
import {Poster} from '@/components/contents/poster';
import {WatchedPercentBar} from '@/components/contents/watched-percent-bar';
import {StatusScreen} from '@/components/layouts/status-screen';
import {Message} from '@/components/message';
import {PlayOrRequestCircle} from '@/components/requests/play-or-request-button';

/** The name of the screen readers' action that removes a Content from the Playlist */
const REMOVE_ACTION = 'remove';

/**
 * An open Playlist, under its name: who has it and what it holds, then its Contents, the last added
 * first, which load more as the User scrolls, and open their Content's screen. Its header has Add
 * for the Users who can edit it, and Share, Rename and Delete for its owner. Those who can edit it
 * remove a Content by swiping its row.
 */
export function PlaylistScreen({playlistId}: {playlistId: string}) {
  const {t} = useTranslation('core');
  const {status, playlist, isOwner, canEdit, retry} = usePlaylist(playlistId);
  const items = usePlaylistItems(playlistId);
  const playlistName = usePlaylistName();

  if (status === 'not_found') {
    return <StatusScreen description={t($ => $.core.playlists.notFound)} actions={[]} />;
  }
  if (status === 'failed') {
    return (
      <StatusScreen
        description={t($ => $.core.errors.somethingWentWrong)}
        actions={[{label: t($ => $.core.controls.tryAgain), onPress: retry}]}
      />
    );
  }
  if (!playlist) {
    return (
      <View className="flex-1 items-center justify-center">
        <ActivityIndicator accessibilityLabel={t($ => $.core.contents.loading)} />
      </View>
    );
  }

  return (
    <>
      <Stack.Screen options={{title: playlistName(playlist)}} />
      {canEdit && <PlaylistActions playlist={playlist} isOwner={isOwner} />}
      <FlatList
        data={items.items}
        keyExtractor={item => item.id}
        renderItem={({item}) => (
          <PlaylistItemRow item={item} playlist={playlist} canRemove={canEdit} />
        )}
        onEndReached={items.loadMore}
        // A screen ahead, so the next page is there before the User reaches the end
        onEndReachedThreshold={1}
        ListHeaderComponent={<PlaylistDetails playlist={playlist} isOwner={isOwner} />}
        ListEmptyComponent={<ItemsStatus items={items} playlist={playlist} canEdit={canEdit} />}
        contentContainerClassName="grow pb-4"
        // Under the translucent header of iOS
        contentInsetAdjustmentBehavior="automatic"
      />
    </>
  );
}

/**
 * The header's buttons: Add, which opens a search, then, for the owner, a menu with Share, Rename,
 * except for To Watch, and Delete, which asks first.
 */
function PlaylistActions({playlist, isOwner}: {playlist: Playlist; isOwner: boolean}) {
  const {t} = useTranslation('core');
  const playlistName = usePlaylistName();
  const deleteConfirmation = useDeleteConfirmation();
  const deletePlaylist = useMutation(deletePlaylistMutation);
  const params = {playlistId: playlist.id};

  const confirmDelete = () => {
    Alert.alert(
      t($ => $.core.playlists.deletePlaylist),
      deleteConfirmation(playlist),
      [
        {text: t($ => $.core.controls.cancel), style: 'cancel'},
        {
          text: t($ => $.core.playlists.delete),
          style: 'destructive',
          onPress: () => {
            // Back to the Playlists first, which the Playlist leaves once it's deleted, rather than
            // showing that it's gone
            router.back();
            deletePlaylist.mutateAsync(playlist.id).then(
              () => {
                toast.success(t($ => $.core.playlists.deleted));
              },
              () => {
                toast.error(t($ => $.core.errors.somethingWentWrong));
              },
            );
          },
        },
      ],
    );
  };

  // Android can't draw SF Symbols, which it leaves out of the menu
  return (
    <Stack.Toolbar placement="right">
      <Stack.Toolbar.Button
        icon={Platform.OS === 'android' ? addIcon : 'plus'}
        accessibilityLabel={t($ => $.core.playlists.add)}
        onPress={() => {
          router.push({pathname: '/add/[playlistId]', params});
        }}
      />
      {isOwner && (
        <Stack.Toolbar.Menu
          icon={Platform.OS === 'android' ? moreIcon : 'ellipsis'}
          accessibilityLabel={t($ => $.core.playlists.actionsFor, {
            playlist: playlistName(playlist),
          })}
        >
          <Stack.Toolbar.MenuAction
            icon="person.crop.circle.badge.plus"
            onPress={() => {
              router.push({pathname: '/share/[playlistId]', params});
            }}
          >
            {t($ => $.core.playlists.share)}
          </Stack.Toolbar.MenuAction>
          <Stack.Toolbar.MenuAction
            icon="pencil"
            hidden={playlist.is_to_watch}
            onPress={() => {
              router.push({pathname: '/rename/[playlistId]', params});
            }}
          >
            {t($ => $.core.playlists.renamePlaylist)}
          </Stack.Toolbar.MenuAction>
          <Stack.Toolbar.MenuAction icon="trash" destructive onPress={confirmDelete}>
            {t($ => $.core.playlists.deletePlaylist)}
          </Stack.Toolbar.MenuAction>
        </Stack.Toolbar.Menu>
      )}
    </Stack.Toolbar>
  );
}

/**
 * Who has the Playlist and what it holds: who created it, for the Users it's shared with, whether
 * it's private or whom it's shared with, and how many Contents of each type it holds.
 */
function PlaylistDetails({playlist, isOwner}: {playlist: Playlist; isOwner: boolean}) {
  const {t} = useTranslation('core');
  const user = useCurrentUser();
  const sharedWithUsers = useSharedWith();
  const contentCounts = useContentCounts();
  const subtleForeground = String(useCSSVariable('--color-subtle-foreground'));
  const {users: sharedWith, names: sharedWithNames} = sharedWithUsers(playlist, user.id);

  return (
    <View className="flex-row flex-wrap items-center gap-x-4 gap-y-2 px-4 pt-2 pb-4">
      {!isOwner && (
        <Detail>
          <UserAvatar user={playlist.owner} size="sm" />
          <Text className="text-sm text-muted-foreground">
            <Trans
              t={t}
              i18nKey={$ => $.core.playlists.createdBy}
              values={{name: playlist.owner.username}}
              components={{owner: <Text className="font-semibold text-foreground" />}}
            />
          </Text>
        </Detail>
      )}
      {sharedWith.length === 0 ? (
        <Detail>
          <View accessibilityElementsHidden importantForAccessibility="no-hide-descendants">
            <SymbolView
              name={{ios: 'lock.fill', android: 'lock'}}
              tintColor={subtleForeground}
              size={14}
            />
          </View>
          <Text className="text-sm text-muted-foreground">{t($ => $.core.playlists.private)}</Text>
        </Detail>
      ) : (
        <Detail>
          <UserAvatars users={sharedWith} />
          <Text className="shrink text-sm text-muted-foreground">
            {t($ => $.core.playlists.sharedWithNames, {names: sharedWithNames})}
          </Text>
        </Detail>
      )}
      {playlist.content_counts.length > 0 && (
        <Text className="text-sm text-muted-foreground">
          {contentCounts(playlist.content_counts)}
        </Text>
      )}
    </View>
  );
}

/** One of a Playlist's details: its icon or avatars, then its text. */
function Detail({children}: {children: ReactNode}) {
  return <View className="shrink flex-row items-center gap-1.5">{children}</View>;
}

/**
 * A Content in the Playlist: its poster, with how far the User got, title, year and type, and who
 * added it once the Playlist is shared. It opens the Content's screen, and ends with the Content's
 * Play or Request button. The Users who can edit the Playlist swipe it to remove it, which hides it
 * at once, and says so in a toast.
 */
function PlaylistItemRow({
  item,
  playlist,
  canRemove,
}: {
  item: PlaylistItem;
  playlist: Playlist;
  canRemove: boolean;
}) {
  const {t} = useTranslation(['mobile', 'core']);
  const playlistName = usePlaylistName();
  const formatContentDetails = useFormatPlaylistContentDetails();
  const addedBy = useAddedBy();
  const remove = useMutation(removeFromPlaylistMutation);
  const {content} = item;
  const watched = useContentWatchedPercent(content.id);
  const removeLabel = t($ => $.core.playlists.removeFrom, {playlist: playlistName(playlist)});

  const removeContent = () => {
    // The row is gone once the Playlist reloads, so the toast doesn't wait for the row
    remove.mutateAsync({playlistId: playlist.id, contentId: content.id}).then(
      () => {
        toast.success(
          t($ => $.core.playlists.removed, {
            title: content.title,
            playlist: playlistName(playlist),
          }),
        );
      },
      () => {
        toast.error(t($ => $.core.errors.somethingWentWrong));
      },
    );
  };
  if (remove.isPending) {
    return null;
  }

  const row = (
    <View className="flex-row items-center bg-background pr-4">
      <Pressable
        accessibilityRole="button"
        // Screen readers remove it through the row's actions, as they can't swipe it
        accessibilityActions={canRemove ? [{name: REMOVE_ACTION, label: removeLabel}] : undefined}
        onAccessibilityAction={event => {
          if (event.nativeEvent.actionName === REMOVE_ACTION) {
            removeContent();
          }
        }}
        onPress={() => {
          openContentScreen(content);
        }}
        className="flex-1 flex-row items-center gap-4 px-4 py-2 active:bg-pressed focus:bg-accent"
      >
        <View className="overflow-hidden rounded-lg">
          <Poster image={content.poster} width={56} />
          {watched && <WatchedPercentBar watched={watched} />}
        </View>
        <View className="flex-1 gap-1">
          <Text className="text-base font-semibold text-foreground" numberOfLines={2}>
            {content.title}
          </Text>
          <Text className="text-sm text-muted-foreground">{formatContentDetails(content)}</Text>
          {playlist.shared_with.length > 0 && (
            <View className="flex-row items-center gap-1.5">
              <UserAvatar user={item.added_by} size="sm" />
              <Text numberOfLines={1} className="shrink text-xs text-subtle-foreground">
                {addedBy(item)}
              </Text>
            </View>
          )}
        </View>
      </Pressable>
      <PlayOrRequestCircle content={content} />
    </View>
  );
  if (!canRemove) {
    return row;
  }
  return (
    <SwipeToRemove label={t($ => $.mobile.playlists.remove)} onRemove={removeContent}>
      {row}
    </SwipeToRemove>
  );
}

/**
 * A row that the User swipes to the left to show Remove at its end, which removes it, as the
 * platform's lists do. Screen readers skip the button: the row needs an action that removes it.
 */
function SwipeToRemove({
  label,
  onRemove,
  children,
}: {
  label: string;
  onRemove: () => void;
  children: ReactNode;
}) {
  return (
    <ReanimatedSwipeable
      friction={2}
      rightThreshold={40}
      overshootRight={false}
      renderRightActions={(_progress, _translation, swipeable) => (
        <Pressable
          accessibilityElementsHidden
          importantForAccessibility="no-hide-descendants"
          onPress={() => {
            swipeable.close();
            onRemove();
          }}
          className="w-24 items-center justify-center bg-destructive active:bg-destructive-active"
        >
          <Text className="text-sm font-semibold text-destructive-foreground">{label}</Text>
        </Pressable>
      )}
    >
      {children}
    </ReanimatedSwipeable>
  );
}

/**
 * What shows in place of the Playlist's Contents: a spinner, an error, or, while it holds none,
 * what to add, with Add for the Users who can edit it.
 */
function ItemsStatus({
  items,
  playlist,
  canEdit,
}: {
  items: PlaylistItems;
  playlist: Playlist;
  canEdit: boolean;
}) {
  const {t} = useTranslation('core');

  switch (items.status) {
    case 'loading':
      return (
        <View className="grow items-center justify-center p-6">
          <ActivityIndicator accessibilityLabel={t($ => $.core.contents.loading)} />
        </View>
      );
    case 'not_found':
      return <Message text={t($ => $.core.playlists.notFound)} />;
    case 'failed':
      return (
        <Message text={t($ => $.core.errors.somethingWentWrong)}>
          <Button
            variant="outlined"
            label={t($ => $.core.controls.tryAgain)}
            onPress={items.retry}
          />
        </Message>
      );
    case 'done':
      break;
  }
  if (!canEdit) {
    return (
      <Message
        title={t($ => $.core.playlists.nothingHereYet)}
        text={t($ => $.core.playlists.emptyHintOfOwner, {name: playlist.owner.username})}
      />
    );
  }
  return (
    <Message
      title={t($ => $.core.playlists.nothingHereYet)}
      text={t($ => $.core.playlists.emptyHint)}
    >
      <Button
        variant="filled"
        label={t($ => $.core.playlists.add)}
        onPress={() => {
          router.push({pathname: '/add/[playlistId]', params: {playlistId: playlist.id}});
        }}
      />
    </Message>
  );
}
