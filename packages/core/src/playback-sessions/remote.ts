/**
 * The Remote: what the TV plays, and controlling it from any of the User's devices. The TV bar shows
 * the same, on every other screen.
 */
import {
  keepPreviousData,
  mutationOptions,
  queryOptions,
  useMutation,
  useQuery,
  useQueryClient,
} from '@tanstack/react-query';
import {
  controlTvMutation,
  hasCode,
  type Image,
  listUpNext,
  listUpNextQueryKey,
  type PlaybackMedia,
  type PlaybackPart,
  type RemoteCommand,
  type TvPlayback,
} from '@watchclub/api';
import type {TFunction} from 'i18next';
import {useEffect, useState} from 'react';
import {useTranslation} from 'react-i18next';
import {useFormatRuntime} from '../contents/content';
import {episodeCode, episodesCode} from '../contents/episode-code';
import {type Thumbnail, useThumbnails} from '../playback/thumbnails';
import {mediaSubtitle} from '../playback/titles';
import {playbackSessionQuery, reloadPlaybackSession, tvPlaybackQuery} from './playback-session';

/** The seconds that a press on Back or Forward moves the TV by. */
export const SKIP_SECONDS = 10;

/** The Remote and the TV bar's view of what the TV plays, and its controls. */
export interface Remote {
  /** As Google Cast names it, such as Living Room */
  tvName: string;
  isPaused: boolean;
  titles: PlayingTitles;
  /** The Media's picture, else its Content's */
  image: Image | null;
  /** The video's, which show while the User drags the seek bar: none until the server made them */
  thumbnails: Thumbnail[];
  /** The TV's position in the video now: it moves on by itself between the TV's reports */
  positionSeconds: number;
  durationSeconds: number;
  /** Null for a video without sound */
  audio: RemoteChoices | null;
  subtitles: RemoteChoices;
  quality: RemoteChoices;
  playOrPause: () => void;
  /** Moves the TV by some seconds, back when they're negative */
  skip: (seconds: number) => void;
  seek: (positionSeconds: number) => void;
  /** Returns the message that says the cast stopped, or null when that failed */
  stopCasting: () => Promise<string | null>;
}

/** The titles of what a TV plays. */
interface PlayingTitles {
  /**
   * The titles of the TV Show Episodes, such as "Make It Pay · FidoNet" for a file of two, or the
   * Content's with its Part, such as "Toro Ávila vs Edgar Lindholm · Main Card"
   */
  title: string;
  /**
   * The TV Show and its Episode, such as "Corner Booth · S06E15 · Part 2", or null for another
   * Content
   */
  subtitle: string | null;
  /** Both in the one line of the TV bar: the subtitle, else the title */
  oneLine: string;
}

/** The choices of audio, subtitles or Quality, of which the TV plays one. */
export interface RemoteChoices {
  options: RemoteChoice[];
  /** The one the TV plays */
  selectedId: string | null;
  pick: (id: string | null) => void;
}

/** A track or a Quality to pick. */
export interface RemoteChoice {
  /** Null for no subtitles, and for the Auto Quality */
  id: string | null;
  label: string;
}

/**
 * Returns the TV's position now, from the one it had at `positionAt`, in milliseconds since the
 * epoch: it went on since, unless it's paused.
 */
export function positionNow(
  {position_seconds, is_paused, duration_seconds}: TvPlayback,
  positionAt: number,
  now: number,
): number {
  const secondsSince = is_paused ? 0 : Math.max(now - positionAt, 0) / 1000;
  return Math.min(position_seconds + secondsSince, duration_seconds);
}

/** The mutation that sends a command to the TV. */
export const remoteCommandMutation = mutationOptions({
  ...controlTvMutation(),
  // Fails at once when the device is offline, rather than reach the TV once it's back
  networkMode: 'always',
  // Shows where the User moves the TV, until the TV says where it is
  onMutate: ({body: command}, {client}) => {
    if (command.kind === 'seek') {
      // biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
      const moved = {position_seconds: command.position_seconds};
      client.setQueryData(playbackSessionQuery.queryKey, session =>
        session?.tv ? {...session, tv: {...session.tv, ...moved}} : session,
      );
    }
  },
  // The Remote may show something old, as once the TV stopped, or after a seek that failed
  onError: (_error, _command, _onMutateResult, {client}) => {
    void reloadPlaybackSession(client);
  },
});

/**
 * Returns the Remote of the TV that the User is on, null while they aren't on one, or undefined until
 * the API says. `onFailed` gets the message to show when a command didn't reach the TV.
 */
export function useRemote(onFailed: (message: string) => void): Remote | null | undefined {
  const {t} = useTranslation('core');
  const queryClient = useQueryClient();
  const {data: tv, dataUpdatedAt: positionAt, isPending} = useQuery(tvPlaybackQuery);
  const send = useSendToTv(onFailed);
  const thumbnails = useThumbnails(tv?.media_file_id);
  const now = useNow(tv?.is_paused === false);

  if (!tv) {
    return isPending ? undefined : null;
  }

  const seek = (seconds: number) => {
    const position = Math.min(Math.max(seconds, 0), tv.duration_seconds);
    // biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
    void send({kind: 'seek', position_seconds: position});
  };

  return {
    tvName: tv.tv_name,
    isPaused: tv.is_paused,
    titles: playingTitles(tv.content.title, tv, number => t($ => $.core.player.part, {number})),
    image: tv.image,
    thumbnails,
    positionSeconds: positionNow(tv, positionAt, now),
    durationSeconds: tv.duration_seconds,
    audio: tv.audio_tracks.length === 0 ? null : audioChoices(tv, send),
    subtitles: subtitlesChoices(tv, send, t),
    quality: qualityChoices(tv, send, t),
    playOrPause: () => {
      void send({kind: tv.is_paused ? 'play' : 'pause'});
    },
    skip: seconds => {
      // From the cache, as the last press may not be drawn yet
      const latest = queryClient.getQueryState(playbackSessionQuery.queryKey);
      if (latest?.data?.tv) {
        seek(positionNow(latest.data.tv, latest.dataUpdatedAt, Date.now()) + seconds);
      }
    },
    seek,
    stopCasting: async () => {
      const hasStopped = await send({kind: 'stop_casting'});
      return hasStopped ? t($ => $.core.remote.stoppedCasting, {tv: tv.tv_name}) : null;
    },
  };
}

/** Sends a command to the TV, and resolves with whether it reached it. */
type SendToTv = (command: RemoteCommand) => Promise<boolean>;

/**
 * Returns what sends commands to the TV. Nothing says that one came too late, as once the TV stopped:
 * the Remote then shows it.
 */
function useSendToTv(onFailed: (message: string) => void): SendToTv {
  const {t} = useTranslation('core');
  const {mutateAsync} = useMutation(remoteCommandMutation);

  return async command => {
    try {
      await mutateAsync({body: command});
      return true;
    } catch (error) {
      if (!hasCode(error, 'not_on_tv') && !hasCode(error, 'not_available')) {
        onFailed(t($ => $.core.errors.somethingWentWrong));
      }
      return false;
    }
  };
}

/** Returns the time, which goes on every second while it `isRunning`. */
function useNow(isRunning: boolean): number {
  const [now, setNow] = useState(() => Date.now());

  useEffect(() => {
    if (!isRunning) {
      return;
    }
    const timer = setInterval(() => {
      setNow(Date.now());
    }, 1000);
    return () => {
      clearInterval(timer);
    };
  }, [isRunning]);

  return now;
}

function audioChoices(tv: TvPlayback, send: SendToTv): RemoteChoices {
  return {
    options: tv.audio_tracks.map(track => ({id: track.id, label: track.name})),
    selectedId: tv.audio_track_id,
    pick: id => {
      if (id !== null) {
        // biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
        void send({kind: 'pick_audio', track_id: id});
      }
    },
  };
}

function subtitlesChoices(tv: TvPlayback, send: SendToTv, t: TFunction<'core'>): RemoteChoices {
  return {
    options: [
      {id: null, label: t($ => $.core.player.subtitlesOff)},
      ...tv.text_tracks.map(track => ({id: track.id, label: track.name})),
    ],
    selectedId: tv.text_track_id,
    pick: id => {
      // biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
      void send({kind: 'pick_subtitles', track_id: id});
    },
  };
}

/** Returns the Qualities, after Auto unless there's only one, which the TV then plays. */
export function qualityChoices(
  tv: TvPlayback,
  send: SendToTv,
  t: TFunction<'core'>,
): RemoteChoices {
  const qualities: RemoteChoice[] = tv.qualities.map(({name, height}) => ({
    id: name,
    label: name === 'original' ? t($ => $.core.player.originalWithHeight, {height}) : name,
  }));
  const [onlyQuality] = qualities;
  const hasOneQuality = onlyQuality !== undefined && qualities.length === 1;
  return {
    options: hasOneQuality
      ? qualities
      : [{id: null, label: t($ => $.core.player.auto)}, ...qualities],
    selectedId: hasOneQuality ? onlyQuality.id : tv.quality,
    pick: quality => {
      void send({kind: 'pick_quality', quality});
    },
  };
}

/** A Media File, as its titles come from it. */
interface TitledMediaFile {
  media: readonly PlaybackMedia[];
  parts: readonly PlaybackPart[];
}

/** Returns the titles of a Media File of the Content with this title. */
export function playingTitles(
  contentTitle: string,
  {media, parts}: TitledMediaFile,
  numberedPart: (number: number) => string,
): PlayingTitles {
  // i18next-instrument-ignore: a separator, the same in every language
  const oneLine = [contentTitle, mediaSubtitle(media, parts, numberedPart)]
    .filter(part => part !== null)
    .join(' · ');
  if (episodesCode(media) === null) {
    return {title: oneLine, subtitle: null, oneLine};
  }
  // i18next-instrument-ignore: a separator, the same in every language
  const title = media.map(episode => episode.title ?? episodeCode(episode)).join(' · ');
  return {title, subtitle: oneLine, oneLine};
}

/**
 * Returns the query of what plays after a Media File on the TV. Each has its own, as only another
 * Media File changes it, while the Playback Session changes with every report of the TV.
 */
function upNextQuery(mediaFileId?: string) {
  return queryOptions({
    queryKey: [...listUpNextQueryKey(), mediaFileId],
    queryFn: async ({signal}) => {
      const {data} = await listUpNext({signal, throwOnError: true});
      return data;
    },
    enabled: mediaFileId !== undefined,
    // The last list stays until the next one loads
    placeholderData: keepPreviousData,
  });
}

/** A video that plays after the one on the TV, which a press plays now. */
export interface UpNextVideo {
  /** Its Media File's ID */
  id: string;
  title: string;
  /** The TV Show Episode and the runtime, such as "S06E16 · Part 1 · 24 min" */
  details: string;
  image: Image | null;
  play: () => void;
}

/** Returns what plays after the video on the TV: none when it stops there, and while it loads. */
export function useUpNext(onFailed: (message: string) => void): UpNextVideo[] {
  const {t} = useTranslation('core');
  const formatRuntime = useFormatRuntime();
  const {data: tv} = useQuery(tvPlaybackQuery);
  const {data: upNext} = useQuery(upNextQuery(tv?.media_file_id));
  const send = useSendToTv(onFailed);
  if (!tv || upNext === undefined) {
    return [];
  }

  const numberedPart = (number: number) => t($ => $.core.player.part, {number});
  return upNext.map(item => {
    const isEpisode = episodesCode(item.media) !== null;
    const episode = isEpisode ? mediaSubtitle(item.media, item.parts, numberedPart) : null;
    return {
      id: item.media_file_id,
      title: playingTitles(tv.content.title, item, numberedPart).title,
      // i18next-instrument-ignore: a separator, the same in every language
      details: [episode, formatRuntime(item.duration_seconds)]
        .filter(part => part !== null)
        .join(' · '),
      image: item.image,
      play: () => {
        // biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
        void send({kind: 'play_media_file', media_file_id: item.media_file_id});
      },
    };
  });
}

/** Returns a position in a video as its clock shows it, such as "1:02:03" or "2:03". */
export function formatPosition(positionSeconds: number): string {
  const totalSeconds = Math.max(Math.floor(positionSeconds), 0);
  const hours = Math.floor(totalSeconds / 3600);
  const minutes = Math.floor((totalSeconds % 3600) / 60);
  const seconds = String(totalSeconds % 60).padStart(2, '0');
  return hours === 0
    ? `${minutes}:${seconds}`
    : `${hours}:${String(minutes).padStart(2, '0')}:${seconds}`;
}
