import {FieldGroup, ListItem, Text, TextInput, type TextInputRef} from '@expo/ui';
import {useMutation} from '@tanstack/react-query';
import type {ContentType, ExternalContentId} from '@watchclub/api';
import {useCurrentUser} from '@watchclub/core/accounts/current-user';
import {
  addToPlaylistMutation,
  removeFromPlaylistMutation,
  useContentPlaylists,
  useNewPlaylistFormOptions,
} from '@watchclub/core/playlists/playlists';
import {usePlaylistName, useSharingLine} from '@watchclub/core/playlists/words';
import {Stack, useLocalSearchParams} from 'expo-router';
import {useRef} from 'react';
import {useTranslation} from 'react-i18next';
import {toast} from 'sonner-native';
import {useCSSVariable} from 'uniwind';
import {useAppForm} from '@/components/forms/form';
import {SheetScreen} from '@/components/layouts/sheet-screen';
import {type Checks, checkRows} from '@/components/lists/check-rows';
import {Feedback} from '@/components/text';

/**
 * Add to playlist, which a Content's screen opens over itself: the User's Playlists, and the shared
 * ones they can edit, each checked while it holds the Content, which checking adds and unchecking
 * removes at once. Under them, a New playlist field starts one with the Content, which then shows
 * above, checked.
 */
export default function AddToPlaylist() {
  const {t} = useTranslation(['mobile', 'core']);
  const primary = String(useCSSVariable('--color-primary'));
  const {contentId, contentType, externalId, title} = useLocalSearchParams<{
    contentId: string;
    contentType: ContentType;
    externalId: string;
    title: string;
  }>();
  // biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
  const content: ExternalContentId = {content_type: contentType, external_id: externalId};
  const playlistChecks = usePlaylistChecks({contentId, content, title});
  const nameInput = useRef<TextInputRef>(null);
  const form = useAppForm(
    useNewPlaylistFormOptions({
      content,
      onCreated: () => {
        nameInput.current?.clear();
      },
    }),
  );
  const createPlaylist = () => {
    void form.handleSubmit();
  };

  // The field wraps the screen, as its sections must be the list's own children
  return (
    <>
      <Stack.Screen options={{title: t($ => $.core.playlists.addContentToPlaylist, {title})}} />
      <form.Field name="name">
        {field => (
          <form.Subscribe selector={state => state.isSubmitting}>
            {isSubmitting => (
              <SheetScreen>
                <FieldGroup.Section>
                  {checkRows(playlistChecks)}
                  <FieldGroup.SectionFooter>
                    <Feedback hint={t($ => $.core.playlists.addToPlaylistDescription)} />
                  </FieldGroup.SectionFooter>
                </FieldGroup.Section>
                <FieldGroup.Section title={t($ => $.core.playlists.newPlaylist)}>
                  <TextInput
                    ref={nameInput}
                    accessibilityLabel={t($ => $.core.playlists.newPlaylist)}
                    placeholder={t($ => $.core.playlists.namePlaceholder)}
                    editable={!isSubmitting}
                    returnKeyType="done"
                    onChangeText={text => {
                      field.handleChange(text);
                    }}
                    onSubmitEditing={createPlaylist}
                  />
                  <ListItem onPress={isSubmitting ? undefined : createPlaylist}>
                    <Text textStyle={{color: primary}}>{t($ => $.mobile.playlists.create)}</Text>
                  </ListItem>
                  <FieldGroup.SectionFooter>
                    <Feedback
                      error={field.errors[0]?.message ?? form.state.errors[0]?.message}
                      hint={t($ => $.core.playlists.privateUntilShared)}
                    />
                  </FieldGroup.SectionFooter>
                </FieldGroup.Section>
              </SheetScreen>
            )}
          </form.Subscribe>
        )}
      </form.Field>
    </>
  );
}

/**
 * Returns the checks of the Playlists the User can add the Content to, each checked while it holds
 * it, for `checkRows`. A check changes at once, and a toast says when the change failed.
 */
function usePlaylistChecks({
  contentId,
  content,
  title,
}: {
  contentId: string;
  content: ExternalContentId;
  title: string;
}): Checks<string> {
  const {t} = useTranslation('core');
  const user = useCurrentUser();
  const playlistName = usePlaylistName();
  const sharingLine = useSharingLine();
  const {editable} = useContentPlaylists(contentId);
  const add = useMutation(addToPlaylistMutation);
  const remove = useMutation(removeFromPlaylistMutation);
  const addingTo = add.isPending ? add.variables.playlistId : undefined;
  const removingFrom = remove.isPending ? remove.variables.playlistId : undefined;
  const checkedIds = editable
    .filter(
      ({playlist, holdsContent}) =>
        playlist.id === addingTo || (holdsContent && playlist.id !== removingFrom),
    )
    .map(({playlist}) => playlist.id);

  const toggle = (playlistId: string) => {
    if (checkedIds.includes(playlistId)) {
      remove.mutate(
        {playlistId, contentId},
        {
          onError: () => {
            toast.error(t($ => $.core.errors.somethingWentWrong));
          },
        },
      );
    } else {
      add.mutate(
        {playlistId, content},
        {
          onError: () => {
            toast.error(t($ => $.core.playlists.addFailed, {title}));
          },
        },
      );
    }
  };

  return {
    options: editable.map(({playlist}) => ({
      value: playlist.id,
      label: playlistName(playlist),
      description: sharingLine(playlist, user.id),
    })),
    value: checkedIds,
    disabled: add.isPending || remove.isPending,
    onChange: picked => {
      // One check changes at a time: the Playlist in either list but not both
      const changed = [...picked, ...checkedIds].find(
        playlistId => picked.includes(playlistId) !== checkedIds.includes(playlistId),
      );
      if (changed !== undefined) {
        toggle(changed);
      }
    },
  };
}
