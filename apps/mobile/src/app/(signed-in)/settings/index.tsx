import {FieldGroup, Switch} from '@expo/ui';
import {useMutation, useQuery} from '@tanstack/react-query';
import {useCurrentUser} from '@watchclub/core/accounts/current-user';
import {
  labelOf,
  savePreferencesMutation,
  useTrackLanguageOptions,
} from '@watchclub/core/accounts/preferences';
import {kindlesQuery} from '@watchclub/core/kindles/kindles';
import {useLocaleNames} from '@watchclub/core/l10n';
import {useTranslation} from 'react-i18next';
import {Platform} from 'react-native';
import {toast} from 'sonner-native';
import {ListScreen} from '@/components/layouts/list-screen';
import {linkRow} from '@/components/lists/link-row';
import {Feedback} from '@/components/text';

/**
 * Settings, where Users choose their User Preferences, connect their Kindles and change their
 * password: each row opens the screen to change it, but Prefer SDH, a switch. Then About, with
 * TMDB's notice.
 */
export default function Settings() {
  const {t} = useTranslation(['core', 'mobile']);
  const localeNames = useLocaleNames();
  const options = useTrackLanguageOptions();
  const user = useCurrentUser();
  const {preferences} = user;
  const savePrefersSdh = useMutation(savePreferencesMutation);
  // A TV can't send Books, so it doesn't show the Kindles
  const {data: kindles} = useQuery({...kindlesQuery, enabled: !Platform.isTV});
  const languagesWithoutSubtitles = options.languages
    .filter(option => preferences.languages_without_subtitles.includes(option.value))
    .map(option => option.label);
  // The new value while it saves, then the saved one, which a failure goes back to
  const prefersSdh =
    (savePrefersSdh.isPending ? savePrefersSdh.variables.changes.prefers_sdh : undefined) ??
    preferences.prefers_sdh;

  return (
    <ListScreen>
      <FieldGroup.Section>
        {linkRow({
          label: t($ => $.core.settings.language),
          value: localeNames[preferences.locale],
          href: '/settings/language',
        })}
      </FieldGroup.Section>
      <FieldGroup.Section title={t($ => $.core.settings.audioAndSubtitles)}>
        {linkRow({
          label: t($ => $.core.settings.audio),
          value: labelOf(options.audio, preferences.audio_language),
          href: '/settings/audio',
        })}
        {linkRow({
          label: t($ => $.core.settings.subtitles),
          value: labelOf(options.subtitles, preferences.subtitle_language),
          href: '/settings/subtitles',
        })}
        {linkRow({
          label: t($ => $.core.settings.languagesWithoutSubtitles),
          value:
            languagesWithoutSubtitles.length > 0
              ? languagesWithoutSubtitles.join(', ')
              : t($ => $.mobile.settings.noLanguages),
          href: '/settings/languages-without-subtitles',
        })}
        <FieldGroup.SectionFooter>
          <Feedback hint={t($ => $.core.settings.audioAndSubtitlesDescription)} />
        </FieldGroup.SectionFooter>
      </FieldGroup.Section>
      <FieldGroup.Section>
        <Switch
          label={t($ => $.core.settings.preferSdh)}
          value={prefersSdh}
          disabled={savePrefersSdh.isPending}
          onValueChange={value => {
            savePrefersSdh.mutate(
              // biome-ignore lint/style/useNamingConvention: the API's field
              {userId: user.id, changes: {prefers_sdh: value}},
              {
                onSuccess: () => {
                  toast.success(t($ => $.core.settings.audioAndSubtitlesSaved));
                },
              },
            );
          }}
        />
        <FieldGroup.SectionFooter>
          <Feedback
            error={savePrefersSdh.isError ? t($ => $.core.errors.somethingWentWrong) : undefined}
            hint={t($ => $.core.settings.preferSdhDescription)}
          />
        </FieldGroup.SectionFooter>
      </FieldGroup.Section>
      {/* Only once the Instance can send Books */}
      {kindles !== undefined && kindles.sender_address !== null && (
        <FieldGroup.Section title={t($ => $.core.kindles.title)}>
          {kindles.kindles.map(({id, name, address}) =>
            linkRow({label: name, value: address, href: `/settings/kindles/${id}`}),
          )}
          {linkRow({label: t($ => $.core.kindles.add), href: '/settings/kindles/add'})}
          <FieldGroup.SectionFooter>
            <Feedback hint={t($ => $.core.kindles.description)} />
          </FieldGroup.SectionFooter>
        </FieldGroup.Section>
      )}
      <FieldGroup.Section title={t($ => $.core.settings.security)}>
        {linkRow({label: t($ => $.core.user.password), href: '/settings/password'})}
      </FieldGroup.Section>
      <FieldGroup.Section>
        {linkRow({label: t($ => $.core.settings.about), href: '/settings/about'})}
      </FieldGroup.Section>
    </ListScreen>
  );
}
