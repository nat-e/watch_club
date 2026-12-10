import {FieldGroup, TextInput} from '@expo/ui';
import type {Playlist} from '@watchclub/api';
import {usePlaylist, useRenamePlaylistFormOptions} from '@watchclub/core/playlists/playlists';
import {useLocalSearchParams} from 'expo-router';
import {useTranslation} from 'react-i18next';
import {useAppForm} from '@/components/forms/form';
import {EditScreen} from '@/components/layouts/edit-screen';
import {Feedback} from '@/components/text';

/** Rename playlist, which the owner opens over the Playlist, other than To Watch. */
export default function RenamePlaylist() {
  const {playlistId} = useLocalSearchParams<{playlistId: string}>();
  const {playlist} = usePlaylist(playlistId);
  // The Playlist opens over the Playlists that hold it, so it's there unless it's gone meanwhile
  return playlist ? <RenameForm playlist={playlist} /> : null;
}

/** The form that renames the Playlist, which starts with its name. */
function RenameForm({playlist}: {playlist: Playlist}) {
  const {t} = useTranslation('core');
  const form = useAppForm(
    useRenamePlaylistFormOptions(playlist, () => {
      // The sheet closes once it's renamed
    }),
  );

  return (
    <form.Field name="name">
      {field => (
        <form.Subscribe selector={state => state.isSubmitting}>
          {isSubmitting => (
            <EditScreen
              save={async () => {
                await form.handleSubmit();
                if (!form.state.isSubmitSuccessful) {
                  throw new Error("the Playlist wasn't renamed, which the screen shows");
                }
              }}
              isSaving={isSubmitting}
            >
              <FieldGroup.Section>
                <TextInput
                  accessibilityLabel={t($ => $.core.playlists.name)}
                  placeholder={t($ => $.core.playlists.namePlaceholder)}
                  defaultValue={field.value}
                  autoFocus
                  editable={!isSubmitting}
                  onChangeText={text => {
                    field.handleChange(text);
                  }}
                />
                <FieldGroup.SectionFooter>
                  <Feedback error={field.errors[0]?.message ?? form.state.errors[0]?.message} />
                </FieldGroup.SectionFooter>
              </FieldGroup.Section>
            </EditScreen>
          )}
        </form.Subscribe>
      )}
    </form.Field>
  );
}
