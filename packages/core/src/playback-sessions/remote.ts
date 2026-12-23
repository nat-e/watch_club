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
import {type Dispatch, type SetStateAction, useEffect, useState} from 'react';
import {useTranslation} from 'react-i18next';
import {useFormatRuntime} from '../contents/content';
import {episodeCode} from '../contents/episode-code';
import {partName} from '../playback/player';
import {mediaSubtitle} from '../playback/titles';
import {reloadPlaybackSession, tvPlaybackQuery} from './playback-session';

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
  /** The TV Show Episode's title, or the Content's with its Part, such as "UFC 300 · Main Card" */
  title: string;
  /** The TV Show and its Episode, such as "Friends · S06E15 · Part 2", or null for another Content */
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

/** The TV's position in the video at a time, in milliseconds since the epoch. */
export interface KnownPosition {
  seconds: number;
  at: number;
}

/** Returns where the TV is now, from where it was: it went on since, unless it's paused. */
export function positionNow(
  known: KnownPosition,
  {is_paused, duration_seconds}: TvPlayback,
  now: number,
): number {
  const secondsSince = is_paused ? 0 : Math.max(now - known.at, 0) / 1000;
  return Math.min(known.seconds + secondsSince, duration_seconds);
}

/** The mutation that sends a command to the TV. */
const remoteCommandMutation = mutationOptions({
  ...controlTvMutation(),
  // Fails at once when the device is offline, rather than reach the TV once it's back
  networkMode: 'always',
  // The Remote may show something old, as once the TV stopped
  onError: (_error, _command, _onMutateResult, {client}) => {
    void reloadPlaybackSession(client);
  },
});

/**
 * Returns the Remote of the TV that the User is on, or null while they aren't on one. `onFailed` gets
 * the message to show when a command didn't reach the TV.
 */
export function useRemote(onFailed: (message: string) => void): Remote | null {
  const {t} = useTranslation('core');
  const {data: tv, dataUpdatedAt: reportedAt} = useQuery(tvPlaybackQuery);
  const send = useSendToTv(onFailed);
  const now = useNow(tv?.is_paused === false);
  // The position the User just moved the TV to, until the TV says where it is
  const [seekedTo, setSeekedTo] = useState<KnownPosition | null>(null);

  if (!tv) {
    return null;
  }

  const known =
    seekedTo !== null && seekedTo.at > reportedAt
      ? seekedTo
      : {seconds: tv.position_seconds, at: reportedAt};
  const seek = (seconds: number) => {
    void seekTv(Math.min(Math.max(seconds, 0), tv.duration_seconds), send, setSeekedTo);
  };

  return {
    tvName: tv.tv_name,
    isPaused: tv.is_paused,
    titles: playingTitles(tv.content.title, tv, part => partName(part, t)),
    image: tv.image,
    positionSeconds: positionNow(known, tv, now),
    durationSeconds: tv.duration_seconds,
    audio: tv.audio_tracks.length === 0 ? null : audioChoices(tv, send),
    subtitles: subtitlesChoices(tv, send, t),
    quality: qualityChoices(tv, send, t),
    playOrPause: () => {
      void send({kind: tv.is_paused ? 'play' : 'pause'});
    },
    skip: seconds => {
      seek(positionNow(known, tv, Date.now()) + seconds);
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

/**
 * Moves the TV to a position, which the Remote shows at once. When that didn't reach the TV, it
 * forgets the position, unless the User moved the TV again meanwhile.
 */
export async function seekTv(
  positionSeconds: number,
  send: SendToTv,
  setSeekedTo: Dispatch<SetStateAction<KnownPosition | null>>,
): Promise<void> {
  const seekedTo: KnownPosition = {seconds: positionSeconds, at: Date.now()};
  setSeekedTo(seekedTo);
  // biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
  const hasReachedTv = await send({kind: 'seek', position_seconds: positionSeconds});
  if (!hasReachedTv) {
    setSeekedTo(latest => (latest === seekedTo ? null : latest));
  }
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

/** A video that a Media File holds, as its titles come from it. */
interface TitledVideo {
  media: PlaybackMedia;
  parts: readonly PlaybackPart[];
}

/** Returns the titles of a video of the Content with this title. */
export function playingTitles(
  contentTitle: string,
  {media, parts}: TitledVideo,
  namePart: (part: PlaybackPart) => string,
): PlayingTitles {
  // i18next-instrument-ignore: a separator, the same in every language
  const oneLine = [contentTitle, mediaSubtitle(media, parts, namePart)]
    .filter(part => part !== null)
    .join(' · ');
  return media.number_in_group === null
    ? {title: oneLine, subtitle: null, oneLine}
    : {title: media.title ?? episodeCode(media), subtitle: oneLine, oneLine};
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

  const namePart = (part: PlaybackPart) => partName(part, t);
  return upNext.map(item => {
    const isEpisode = item.media.number_in_group !== null;
    const episode = isEpisode ? mediaSubtitle(item.media, item.parts, namePart) : null;
    return {
      id: item.media_file_id,
      title: playingTitles(tv.content.title, item, namePart).title,
      // i18next-instrument-ignore: a separator, the same in every language
      details: [episode, formatRuntime(item.duration_seconds)]
        .filter(part => part !== null)
        .join(' · '),
      image: item.image,
      play: () => {
        const {media, media_file_id} = item;
        // biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
        void send({kind: 'play_media_file', media_id: media.id, media_file_id});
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
