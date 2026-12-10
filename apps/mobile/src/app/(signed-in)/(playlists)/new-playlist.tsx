import {FieldGroup, TextInput} from '@expo/ui';
import {useNewPlaylistFormOptions} from '@watchclub/core/playlists/playlists';
import {router} from 'expo-router';
import {useTranslation} from 'react-i18next';
import {useAppForm} from '@/components/forms/form';
import {EditScreen} from '@/components/layouts/edit-screen';
import {openPlaylistScreen} from '@/components/playlists/playlist-row';
import {Feedback} from '@/components/text';

/**
 * New playlist, which opens over the Playlists: the User names it, and it opens in place of this
 * sheet, private and empty.
 */
export default function NewPlaylist() {
  const {t} = useTranslation(['mobile', 'core']);
  const form = useAppForm(
    useNewPlaylistFormOptions({
      onCreated: playlistId => {
        router.back();
        openPlaylistScreen(playlistId);
      },
    }),
  );

  // The field wraps the screen, as its sections must be the list's own children
  return (
    <form.Field name="name">
      {field => (
        <form.Subscribe selector={state => state.isSubmitting}>
          {isSubmitting => (
            <EditScreen
              saveLabel={t($ => $.mobile.playlists.create)}
              save={async () => {
                await form.handleSubmit();
                if (!form.state.isSubmitSuccessful) {
                  throw new Error("the Playlist wasn't created, which the screen shows");
                }
              }}
              isSaving={isSubmitting}
            >
              <FieldGroup.Section>
                <TextInput
                  accessibilityLabel={t($ => $.core.playlists.name)}
                  placeholder={t($ => $.core.playlists.namePlaceholder)}
                  autoFocus
                  editable={!isSubmitting}
                  returnKeyType="done"
                  onChangeText={text => {
                    field.handleChange(text);
                  }}
                  onSubmitEditing={() => {
                    void form.handleSubmit();
                  }}
                />
                <FieldGroup.SectionFooter>
                  <Feedback
                    error={field.errors[0]?.message ?? form.state.errors[0]?.message}
                    hint={t($ => $.core.playlists.privateUntilShared)}
                  />
                </FieldGroup.SectionFooter>
              </FieldGroup.Section>
            </EditScreen>
          )}
        </form.Subscribe>
      )}
    </form.Field>
  );
}
