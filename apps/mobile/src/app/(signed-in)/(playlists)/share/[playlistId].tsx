import {FieldGroup} from '@expo/ui';
import {useQuery} from '@tanstack/react-query';
import type {UserAccess} from '@watchclub/api';
import {
  playlistAccessQuery,
  type ShareChoice,
  usePlaylist,
  useShareFormOptions,
  useShareSummary,
} from '@watchclub/core/playlists/playlists';
import {usePlaylistName} from '@watchclub/core/playlists/words';
import {Stack, useLocalSearchParams} from 'expo-router';
import {useTranslation} from 'react-i18next';
import {ActivityIndicator, View} from 'react-native';
import {toast} from 'sonner-native';
import {useAppForm} from '@/components/forms/form';
import {EditScreen} from '@/components/layouts/edit-screen';
import {StatusScreen} from '@/components/layouts/status-screen';
import {pickerRow} from '@/components/lists/picker-row';
import {Feedback} from '@/components/text';

/**
 * Share, which the owner opens over the Playlist, under its name: every other User, with no access,
 * View or Edit, which load as it opens, and what that gives. Saving gives each User what Share says.
 */
export default function Share() {
  const {t} = useTranslation('core');
  const {playlistId} = useLocalSearchParams<{playlistId: string}>();
  const {playlist} = usePlaylist(playlistId);
  const playlistName = usePlaylistName();
  const accesses = useQuery(playlistAccessQuery(playlistId));
  const title = playlist
    ? t($ => $.core.playlists.shareTitle, {playlist: playlistName(playlist)})
    : '';

  return (
    <>
      <Stack.Screen options={{title}} />
      {accesses.isError && (
        <StatusScreen
          description={t($ => $.core.errors.somethingWentWrong)}
          actions={[
            {
              label: t($ => $.core.controls.tryAgain),
              onPress: () => {
                void accesses.refetch();
              },
            },
          ]}
        />
      )}
      {accesses.isPending && (
        <View className="flex-1 items-center justify-center">
          <ActivityIndicator accessibilityLabel={t($ => $.core.contents.loading)} />
        </View>
      )}
      {accesses.data && <ShareForm playlistId={playlistId} accesses={accesses.data} />}
    </>
  );
}

/**
 * The form that shares the Playlist: each other User, with a menu that gives them no access, View or
 * Edit, then what that gives, which changes as the User picks.
 */
function ShareForm({playlistId, accesses}: {playlistId: string; accesses: readonly UserAccess[]}) {
  const {t} = useTranslation('core');
  const shareSummary = useShareSummary();
  const form = useAppForm(
    useShareFormOptions(playlistId, accesses, confirmation => {
      toast.success(confirmation);
    }),
  );
  const options: Array<{value: ShareChoice; label: string}> = [
    {value: 'none', label: t($ => $.core.playlists.noAccess)},
    {value: 'view', label: t($ => $.core.playlists.canView)},
    {value: 'edit', label: t($ => $.core.playlists.canEdit)},
  ];

  // The field wraps the screen, as its sections must be the list's own children
  return (
    <form.Field name="choices">
      {field => (
        <form.Subscribe selector={state => state.isSubmitting}>
          {isSubmitting => (
            <EditScreen
              save={async () => {
                await form.handleSubmit();
                if (!form.state.isSubmitSuccessful) {
                  throw new Error("the Playlist wasn't shared, which the screen shows");
                }
              }}
              isSaving={isSubmitting}
            >
              <FieldGroup.Section>
                {field.value.map(({user, choice}) =>
                  pickerRow({
                    label: user.username,
                    accessibilityLabel: t($ => $.core.playlists.accessFor, {name: user.username}),
                    options,
                    value: choice,
                    disabled: isSubmitting,
                    onChange: picked => {
                      field.handleChange(
                        field.value.map(each =>
                          each.user.id === user.id ? {user, choice: picked} : each,
                        ),
                      );
                    },
                  }),
                )}
                <FieldGroup.SectionFooter>
                  <Feedback
                    error={form.state.errors[0]?.message}
                    hint={
                      field.value.length === 0
                        ? t($ => $.core.playlists.nobodyElse)
                        : shareSummary(field.value)
                    }
                  />
                </FieldGroup.SectionFooter>
              </FieldGroup.Section>
              <FieldGroup.Section>
                <FieldGroup.SectionFooter>
                  <Feedback hint={t($ => $.core.playlists.shareDescription)} />
                </FieldGroup.SectionFooter>
              </FieldGroup.Section>
            </EditScreen>
          )}
        </form.Subscribe>
      )}
    </form.Field>
  );
}
