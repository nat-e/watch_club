/**
 * The Versions of a Media: a press on Play asks for them, then opens the Player on the only one, or
 * a pop-up where the User picks one of several. Each app's `PlayButton` draws both.
 */
import {mutationOptions, queryOptions, useMutation, useQuery} from '@tanstack/react-query';
import {hasCode, listVersions, type Version} from '@watchclub/api';
import {useState} from 'react';
import {useTranslation} from 'react-i18next';
import {languageLabel} from '../l10n';
import {definitionName, eachLanguageOnce, formatSize} from '../library/video-details';
import {useIsOnTv} from '../playback-sessions/playback-session';

/**
 * The query of the Versions that the pop-up shows, which has the answer to the last press on Play.
 * It only asks by itself when a link opened the pop-up.
 */
export function versionsQuery(mediaId: string) {
  return queryOptions({
    queryKey: ['versions', mediaId] as const,
    queryFn: async ({signal}) => {
      // biome-ignore lint/style/useNamingConvention: the API's parameters are snake_case
      const {data} = await listVersions({path: {media_id: mediaId}, signal, throwOnError: true});
      return data;
    },
    staleTime: Number.POSITIVE_INFINITY,
  });
}

/**
 * The mutation that asks for the Versions of a Media as the User presses Play. It changes nothing on
 * the server, but as a mutation, it asks at each press: what they last played decides which one the
 * API suggests.
 */
export const askVersionsMutation = mutationOptions({
  mutationFn: async (mediaId: string) => {
    // biome-ignore lint/style/useNamingConvention: the API's parameters are snake_case
    const {data} = await listVersions({path: {media_id: mediaId}, throwOnError: true});
    return data;
  },
  // Fails at once when the device is offline, rather than play once it's back
  networkMode: 'always',
  onSuccess: (versions, mediaId, _onMutateResult, {client}) => {
    client.setQueryData(versionsQuery(mediaId).queryKey, versions);
  },
});

/** The moves that a press on Play leaves to the app, which knows its screens. */
interface PlayPressNavigation {
  /** Opens the Player on the Media File */
  openPlayer: (mediaFileId: string) => void;
  /** Opens the pop-up of the Versions, which plays nothing until the User presses Play in it */
  chooseVersion: () => void;
  /** Gets the message to show when nothing opens */
  onFailed: (message: string) => void;
}

/** A press on Play, as a button shows it. */
export interface PlayPress {
  press: () => void;
  /** Whether it's asking for the Versions: another press then does nothing */
  isLoading: boolean;
}

/** Returns the press that plays the Media, once its User picked one of its Versions if it has several. */
export function usePlayPress(
  mediaId: string,
  {openPlayer, chooseVersion, onFailed}: PlayPressNavigation,
): PlayPress {
  const {t} = useTranslation('core');
  const {mutate, isPending} = useMutation(askVersionsMutation);

  return {
    press: () => {
      if (isPending) {
        return;
      }
      // Its callbacks don't run once the button is gone: nothing opens over the User's next page
      mutate(mediaId, {
        onSuccess: ([suggested, ...others]) => {
          if (suggested !== undefined && others.length === 0) {
            openPlayer(suggested.media_file_id);
          } else {
            chooseVersion();
          }
        },
        onError: error => {
          onFailed(
            hasCode(error, 'not_in_library')
              ? t($ => $.core.player.notFound)
              : t($ => $.core.player.playFailed),
          );
        },
      });
    },
    isLoading: isPending,
  };
}

/** The details that tell a Version from the others, as the app's language writes them. */
export interface VersionDetails {
  /** Its Definition, with HDR, such as "4K HDR" */
  name: string;
  /** Such as "English, French", or empty when its file doesn't say */
  audioLanguages: string;
  /** Such as "48.2 GB" */
  size: string;
  fileName: string;
}

/** Returns the details of a Version, in `language`, such as `fr-FR`. */
export function versionDetails(version: Version, language: string): VersionDetails {
  const definition = definitionName(version.definition);
  const audioLanguages = eachLanguageOnce(
    version.audio_languages.map(code => languageLabel(code, language)),
  );
  return {
    // i18next-instrument-ignore: HDR has the same name in every language
    name: version.is_hdr ? `${definition} HDR` : definition,
    audioLanguages: audioLanguages.map(({name}) => name).join(', '),
    size: formatSize(version.size, language),
    fileName: version.file_name,
  };
}

/** A Version that the pop-up offers. */
export interface VersionOption extends VersionDetails {
  mediaFileId: string;
}

/** The choice between the Versions of a Media, as the pop-up shows it. */
export interface VersionChoice {
  /** The suggested one first. Undefined while they load */
  options?: VersionOption[];
  /** The Media File of the one selected, the suggested one at first, which Play then plays */
  selectedId?: string;
  /** Selects one, which plays nothing */
  select: (mediaFileId: string) => void;
  /** The label of the button that plays the one selected: "Play", or "Play on TV" */
  playLabel: string;
}

/** Returns the choice between the Versions of the Media, from the answer to the last press on Play. */
export function useVersionChoice(mediaId: string): VersionChoice {
  const {t, i18n} = useTranslation('core');
  const isOnTv = useIsOnTv();
  const {data: versions} = useQuery(versionsQuery(mediaId));
  const [pickedId, setPickedId] = useState<string>();

  return {
    options: versions?.map(version => ({
      mediaFileId: version.media_file_id,
      ...versionDetails(version, i18n.language),
    })),
    selectedId: pickedId ?? versions?.[0]?.media_file_id,
    select: setPickedId,
    playLabel: t($ => $.core.contents.play, {context: isOnTv ? 'onTv' : undefined}),
  };
}
