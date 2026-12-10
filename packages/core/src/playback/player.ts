/**
 * The Player: what each app shows while a User watches a Media, and what its controls do. Both apps
 * draw it and leave the rules here.
 */
import {queryOptions, useQuery} from '@tanstack/react-query';
import {client, getPlaybackOptions, type Media} from '@watchclub/api';
import {useTranslation} from 'react-i18next';

/**
 * Returns the URL a player streams the Media File from: the API's, as the mobile app's player
 * only takes whole URLs, where the web app's reads the server's own path.
 */
function streamUrl(path: string): string {
  const instanceUrl = client.getConfig().baseUrl;
  return instanceUrl === undefined ? path : new URL(path, instanceUrl).toString();
}

/** Returns the query of what the Player plays for a Media: its Media Files, with their stream URLs. */
export function playbackQuery(mediaId: string) {
  // biome-ignore lint/style/useNamingConvention: the API's path parameters are snake_case
  return queryOptions(getPlaybackOptions({path: {media_id: mediaId}}));
}

/**
 * Returns the Media that Play starts from a Content's page: its only one, or a TV Show's first
 * Episode in the Library, specials last. None when the Content has none in the Library.
 */
export function mediaToPlay(media: readonly Media[]): Media | undefined {
  const inLibrary = media.filter(item => item.is_in_library);
  // Specials are season 0, which the API lists first
  const seasons = inLibrary.filter(item => item.group_number !== 0);
  return seasons[0] ?? inLibrary[0];
}

/** What the app does when the Player moves to another Media or closes. */
export interface PlayerNavigation {
  /** Opens another Media in the Player, such as the next TV Show Episode */
  openMedia: (mediaId: string) => void;
  /** Leaves the Player, such as when the Media ends */
  close: () => void;
}

/** What the Player shows and does, from `usePlayerPlayback`. */
export interface PlayerPlayback {
  status: 'loading' | 'failed' | 'ready';
  /** The master playlist of the Media File playing, with its token. None until it loads */
  streamUrl?: string;
  /** Such as "Friends" */
  title: string;
  /** Such as "S06E15 · Part 2", or none for a Movie */
  subtitle: string | null;
  /** What the Player says when it can't play the Media */
  errorMessage: string;
  /** Plays what comes after the Media File that ended, or closes the Player */
  handleMediaFileEnded: () => void;
}

/**
 * Returns what the Player shows and does while it plays the Media: the Media File playing, its
 * stream URL and titles, and what happens when it ends. The app passes how it opens another Media
 * and closes the Player, and only draws the rest.
 */
export function usePlayerPlayback(mediaId: string, navigation: PlayerNavigation): PlayerPlayback {
  const {t} = useTranslation('core');
  const playback = useQuery(playbackQuery(mediaId));
  const mediaFile = playback.data?.media_files[0];

  return {
    status: playback.isPending ? 'loading' : mediaFile ? 'ready' : 'failed',
    streamUrl: mediaFile && streamUrl(mediaFile.stream_url),
    title: playback.data?.content.title ?? '',
    subtitle: null,
    errorMessage: t($ => $.core.player.playFailed),
    // A Movie plays as one file: the Player closes when it ends
    handleMediaFileEnded: navigation.close,
  };
}
