/**
 * The Versions of a Media: a press on Play asks for them, then opens the Player on the only one, or
 * a pop-up where the User picks one of several. Each app's `PlayButton` draws both.
 */
import {mutationOptions, queryOptions, useMutation, useQuery} from '@tanstack/react-query';
import {listVersionsOptions, type Version} from '@watchclub/api';
import {useState} from 'react';
import {useTranslation} from 'react-i18next';
import {languageLabel} from '../l10n';
import {definitionName, eachLanguageOnce, formatSize} from '../library/video-details';
import {useIsOnTv} from '../playback-sessions/playback-session';
import {playFailureMessage} from './play-failure';

/**
 * Returns the query of the Versions of the Media. Each press on Play asks for them afresh, and the
 * pop-up shows that answer: it only asks by itself without one, such as when a link opened it.
 */
export function versionsQuery(mediaId: string) {
  return queryOptions({
    // biome-ignore lint/style/useNamingConvention: the API's parameters are snake_case
    ...listVersionsOptions({path: {media_id: mediaId}}),
    // Fails at once when the device is offline, rather than play once it's back
    networkMode: 'always',
    staleTime: Number.POSITIVE_INFINITY,
  });
}

/**
 * The mutation that asks for the Versions of a Media as the User presses Play, whatever the cache
 * has: what they last played decides which one the API suggests. It changes nothing on the server,
 * but what follows a mutation doesn't run once the button that sent it is gone.
 */
export const askVersionsMutation = mutationOptions({
  mutationFn: (mediaId: string, {client}) =>
    client.fetchQuery({...versionsQuery(mediaId), staleTime: 0, retry: false}),
  networkMode: 'always',
});

/** The moves that a press on Play leaves to the app, which knows its screens. */
interface PlayPressNavigation {
  /** Opens the Player on the Media File */
  openPlayer: (mediaFileId: string) => void;
  /** Opens the pop-up of the Media's Versions, which plays nothing until the User presses Play in it */
  chooseVersion: (mediaId: string) => void;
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
            chooseVersion(mediaId);
          }
        },
        onError: error => {
          onFailed(playFailureMessage(error, t));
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
    audioLanguages: capitalized(audioLanguages.map(({name}) => name).join(', '), language),
    size: formatSize(version.size, language),
    fileName: version.file_name,
  };
}

/** Returns the text with a capital, which French doesn't give its languages. */
function capitalized(text: string, language: string): string {
  return text.charAt(0).toLocaleUpperCase(language) + text.slice(1);
}

/** A Version that the pop-up offers. */
export interface VersionOption extends VersionDetails {
  mediaFileId: string;
}

/** The choice between the Versions of a Media, as the pop-up shows it. */
export type VersionChoice =
  | {status: 'loading'}
  /** The pop-up opened without the answer to a press, and asking for them failed */
  | {status: 'failed'; message: string; retry: () => void}
  | ReadyVersionChoice;

/** The choice between Versions that loaded. */
interface ReadyVersionChoice {
  status: 'ready';
  /** The suggested one first */
  options: VersionOption[];
  /** The Media File of the one selected, the suggested one at first, which Play then plays */
  selectedId: string;
  /** Selects one, which plays nothing */
  select: (mediaFileId: string) => void;
  /** The label of the button that plays the one selected: "Play", or "Play on TV" */
  playLabel: string;
}

/** Returns the choice between the Versions of the Media, from the answer to the last press on Play. */
export function useVersionChoice(mediaId: string): VersionChoice {
  const {t, i18n} = useTranslation('core');
  const isOnTv = useIsOnTv();
  const {data: versions = [], error, refetch} = useQuery(versionsQuery(mediaId));
  const [pickedId, setPickedId] = useState<string>();

  const [suggested] = versions;
  if (suggested === undefined) {
    return error === null
      ? {status: 'loading'}
      : {
          status: 'failed',
          message: playFailureMessage(error, t),
          retry: () => {
            void refetch();
          },
        };
  }

  // The one picked can go once they load again, such as when a better one replaces it
  const selected = versions.find(version => version.media_file_id === pickedId) ?? suggested;
  return {
    status: 'ready',
    options: versions.map(version => ({
      mediaFileId: version.media_file_id,
      ...versionDetails(version, i18n.language),
    })),
    selectedId: selected.media_file_id,
    select: setPickedId,
    playLabel: t($ => $.core.contents.play, {context: isOnTv ? 'onTv' : undefined}),
  };
}
