import addIcon from '@expo/material-symbols/add.xml';
import type {Playlist} from '@watchclub/api';
import {type PlaylistsScreen, useMyPlaylists} from '@watchclub/core/playlists/playlists';
import {router, Stack} from 'expo-router';
import {useTranslation} from 'react-i18next';
import {ActivityIndicator, Platform, ScrollView, Text, View} from 'react-native';
import {StatusScreen} from '@/components/layouts/status-screen';
import {TabToolbar} from '@/components/layouts/tab-toolbar';
import {PlaylistRow} from '@/components/playlists/playlist-row';

/**
 * Playlists, where Users find the Playlists they own, then those shared with them, the Shared
 * Unseen ones with a New badge. Each opens over it, as does New playlist from the header.
 */
export default function Playlists() {
  const {t} = useTranslation('core');
  const {status, owned, shared, retry} = useMyPlaylists();
  const openNewPlaylist = () => {
    router.push('/new-playlist');
  };

  return (
    <>
      <TabToolbar>
        <Stack.Toolbar.Button
          // Android can't draw SF Symbols
          icon={Platform.OS === 'android' ? addIcon : 'plus'}
          accessibilityLabel={t($ => $.core.playlists.newPlaylist)}
          onPress={openNewPlaylist}
        />
      </TabToolbar>
      <PlaylistsContent
        status={status}
        owned={owned}
        shared={shared}
        retry={retry}
        openNewPlaylist={openNewPlaylist}
      />
    </>
  );
}

/**
 * The User's Playlists in two groups, or what shows in their place: a spinner, an error, or, when
 * they have none, what Playlists are for, with New playlist.
 */
function PlaylistsContent({
  status,
  owned,
  shared,
  retry,
  openNewPlaylist,
}: PlaylistsScreen & {openNewPlaylist: () => void}) {
  const {t} = useTranslation('core');

  switch (status) {
    case 'loading':
      return (
        <View className="flex-1 items-center justify-center">
          <ActivityIndicator accessibilityLabel={t($ => $.core.contents.loading)} />
        </View>
      );
    case 'failed':
      return (
        <StatusScreen
          description={t($ => $.core.errors.somethingWentWrong)}
          actions={[{label: t($ => $.core.controls.tryAgain), onPress: retry}]}
        />
      );
    case 'done':
      break;
  }
  if (owned.length === 0 && shared.length === 0) {
    return (
      <StatusScreen
        title={t($ => $.core.playlists.noPlaylistsTitle)}
        description={t($ => $.core.playlists.noPlaylistsDescription)}
        actions={[{label: t($ => $.core.playlists.newPlaylist), onPress: openNewPlaylist}]}
      />
    );
  }
  return (
    <ScrollView contentInsetAdjustmentBehavior="automatic" contentContainerClassName="gap-6 py-4">
      {owned.length > 0 && (
        <PlaylistGroup title={t($ => $.core.playlists.yourPlaylists)} playlists={owned} />
      )}
      {shared.length > 0 && (
        <PlaylistGroup title={t($ => $.core.playlists.sharedWithYou)} playlists={shared} />
      )}
    </ScrollView>
  );
}

/** A titled group of Playlists, such as those shared with the User. */
function PlaylistGroup({title, playlists}: {title: string; playlists: readonly Playlist[]}) {
  return (
    <View className="gap-1">
      <Text accessibilityRole="header" className="px-4 font-heading text-xl text-foreground">
        {title}
      </Text>
      {playlists.map(playlist => (
        <PlaylistRow key={playlist.id} playlist={playlist} isNew={playlist.is_shared_unseen} />
      ))}
    </View>
  );
}
