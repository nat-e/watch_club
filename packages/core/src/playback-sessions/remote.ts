/**
 * The Remote: what the User's TV, or their Player in a browser, plays, and controlling it from any of
 * their devices. The TV bar shows the same, on every other screen.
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
  controlScreenMutation,
  hasCode,
  type Image,
  listUpNext,
  listUpNextQueryKey,
  type PlaybackMedia,
  type PlaybackPart,
  type RemoteCommand,
  type ScreenPlayback,
} from '@watchclub/api';
import type {TFunction} from 'i18next';
import {useEffect, useState} from 'react';
import {useTranslation} from 'react-i18next';
import {useFormatRuntime} from '../contents/content';
import {episodeCode, episodesCode} from '../contents/episode-code';
import {forcedSubtitlesOnScreen} from '../playback/forced-subtitles';
import {type Thumbnail, useThumbnails} from '../playback/thumbnails';
import {mediaSubtitle} from '../playback/titles';
import {
  playbackSessionQuery,
  reloadPlaybackSession,
  remotePlayback,
  remotePlaybackQuery,
  useIsOnTv,
} from './playback-session';

/** The Remote and the TV bar's view of what the Screen plays, and its controls. */
export interface Remote {
  /** The one the Screen plays */
  mediaFileId: string;
  /** The TV's name, such as Living Room, or the browser's, such as Chrome on Mac */
  screenName: string;
  /** Whether the Screen is a TV, which the User can stop casting to, rather than a Player in a browser */
  isOnTv: boolean;
  isPaused: boolean;
  titles: PlayingTitles;
  /** The Media's picture, else its Content's */
  image: Image | null;
  /** The video's, which show while the User drags the seek bar: none until the server made them */
  thumbnails: Thumbnail[];
  /** The Screen's position in the video, every second: it moves on by itself between its reports */
  positionSeconds: number;
  /** Returns its position at this instant, for a Player of this device to go on from */
  currentPosition: () => number;
  durationSeconds: number;
  /** Null for a video without sound */
  audio: RemoteChoices | null;
  subtitles: RemoteChoices;
  /** The name of the forced subtitles that show while subtitles are off, or null without */
  forcedSubtitles: string | null;
  /** Null for a Player in a browser, where only its own menu picks one */
  quality: RemoteChoices | null;
  playOrPause: () => void;
  /** Moves the Screen by some seconds, back when they're negative */
  skip: (seconds: number) => void;
  seek: (positionSeconds: number) => void;
  /** Returns the message that says the cast stopped, or null when that failed */
  stopCasting: () => Promise<string | null>;
}

/** The titles of what a Screen plays. */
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

/** The choices of audio, subtitles or Quality, of which the Screen plays one. */
export interface RemoteChoices {
  options: RemoteChoice[];
  /** The one the Screen plays */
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
 * Returns the Screen's position now, from the one it had at `positionAt`, in milliseconds since the
 * epoch: it went on since, unless it's paused.
 */
export function positionNow(
  {position_seconds, is_paused, duration_seconds}: ScreenPlayback,
  positionAt: number,
  now: number,
): number {
  const secondsSince = is_paused ? 0 : Math.max(now - positionAt, 0) / 1000;
  return Math.min(position_seconds + secondsSince, duration_seconds);
}

/** The mutation that sends a command to the Screen. */
export const remoteCommandMutation = mutationOptions({
  ...controlScreenMutation(),
  // Fails at once when the device is offline, rather than reach the Screen once it's back
  networkMode: 'always',
  // Shows where the User moves the Screen, until the Screen says where it is
  onMutate: ({body: command}, {client}) => {
    if (command.kind === 'seek') {
      // biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
      const moved = {position_seconds: command.position_seconds};
      client.setQueryData(
        playbackSessionQuery.queryKey,
        session =>
          session && {
            ...session,
            tv: session.tv && {...session.tv, ...moved},
            player: session.player && {...session.player, ...moved},
          },
      );
    }
  },
  // The Remote may show something old, as once the Screen stopped, or after a seek that failed
  onError: (_error, _command, _onMutateResult, {client}) => {
    void reloadPlaybackSession(client);
  },
});

/**
 * Returns the Remote of the TV that the User is on, or of their Player in a browser, null without
 * either, or undefined until the API says. `onFailed` gets the message to show when a command didn't
 * reach the Screen.
 */
export function useRemote(onFailed: (message: string) => void): Remote | null | undefined {
  const {t} = useTranslation('core');
  const queryClient = useQueryClient();
  const {data: playing, dataUpdatedAt: positionAt, isPending} = useQuery(remotePlaybackQuery);
  const isOnTv = useIsOnTv();
  const send = useSendCommand(onFailed);
  const thumbnails = useThumbnails(playing?.media_file_id);
  const now = useNow(playing?.is_paused === false);

  if (!playing) {
    return isPending ? undefined : null;
  }

  const seek = (seconds: number) => {
    const position = Math.min(Math.max(seconds, 0), playing.duration_seconds);
    // biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
    void send({kind: 'seek', position_seconds: position});
  };

  // From the cache, as the last press may not be drawn yet
  const currentPosition = () => {
    const latest = queryClient.getQueryState(playbackSessionQuery.queryKey);
    const latestPlaying = remotePlayback(latest?.data ?? null);
    return latest && latestPlaying
      ? positionNow(latestPlaying, latest.dataUpdatedAt, Date.now())
      : positionNow(playing, positionAt, Date.now());
  };

  return {
    mediaFileId: playing.media_file_id,
    screenName: playing.screen_name,
    isOnTv,
    isPaused: playing.is_paused,
    titles: playingTitles(playing.content.title, playing, number =>
      t($ => $.core.player.part, {number}),
    ),
    image: playing.image,
    thumbnails,
    positionSeconds: positionNow(playing, positionAt, now),
    currentPosition,
    durationSeconds: playing.duration_seconds,
    audio: playing.audio_tracks.length === 0 ? null : audioChoices(playing, send),
    subtitles: subtitlesChoices(playing, send, t),
    forcedSubtitles: forcedSubtitlesOnScreen(playing)?.name ?? null,
    quality: isOnTv ? qualityChoices(playing, send, t) : null,
    playOrPause: () => {
      void send({kind: playing.is_paused ? 'play' : 'pause'});
    },
    skip: seconds => {
      seek(currentPosition() + seconds);
    },
    seek,
    stopCasting: async () => {
      const hasStopped = await send({kind: 'stop_casting'});
      return hasStopped ? t($ => $.core.remote.stoppedCasting, {tv: playing.screen_name}) : null;
    },
  };
}

/** Sends a command to the Screen, and resolves with whether it reached it. */
type SendCommand = (command: RemoteCommand) => Promise<boolean>;

/**
 * Returns what sends commands to the Screen. Nothing says that one came too late, as once it stopped:
 * the Remote then shows it.
 */
function useSendCommand(onFailed: (message: string) => void): SendCommand {
  const {t} = useTranslation('core');
  const {mutateAsync} = useMutation(remoteCommandMutation);

  return async command => {
    try {
      await mutateAsync({body: command});
      return true;
    } catch (error) {
      if (!hasCode(error, 'no_screen') && !hasCode(error, 'not_available')) {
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

function audioChoices(playing: ScreenPlayback, send: SendCommand): RemoteChoices {
  return {
    options: playing.audio_tracks.map(track => ({id: track.id, label: track.name})),
    selectedId: playing.audio_track_id,
    pick: id => {
      if (id !== null) {
        // biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
        void send({kind: 'pick_audio', track_id: id});
      }
    },
  };
}

function subtitlesChoices(
  playing: ScreenPlayback,
  send: SendCommand,
  t: TFunction<'core'>,
): RemoteChoices {
  return {
    options: [
      {id: null, label: t($ => $.core.player.subtitlesOff)},
      ...playing.text_tracks.map(track => ({id: track.id, label: track.name})),
    ],
    selectedId: playing.text_track_id,
    pick: id => {
      // biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
      void send({kind: 'pick_subtitles', track_id: id});
    },
  };
}

/** Returns the Qualities, after Auto unless there's only one, which the TV then plays. */
export function qualityChoices(
  playing: ScreenPlayback,
  send: SendCommand,
  t: TFunction<'core'>,
): RemoteChoices {
  const qualities: RemoteChoice[] = playing.qualities.map(({name, height}) => ({
    id: name,
    label: name === 'original' ? t($ => $.core.player.originalWithHeight, {height}) : name,
  }));
  const [onlyQuality] = qualities;
  const hasOneQuality = onlyQuality !== undefined && qualities.length === 1;
  return {
    options: hasOneQuality
      ? qualities
      : [{id: null, label: t($ => $.core.player.auto)}, ...qualities],
    selectedId: hasOneQuality ? onlyQuality.id : playing.quality,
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
 * Returns the query of what plays after a Media File on the Screen. Each has its own, as only another
 * Media File changes it, while the Playback Session changes with every report of the Screen.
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

/** A video that plays after the one on the Screen, which a press plays now. */
export interface UpNextVideo {
  /** Its Media File's ID */
  id: string;
  title: string;
  /** The TV Show Episode and the runtime, such as "S06E16 · Part 1 · 24 min" */
  details: string;
  image: Image | null;
  play: () => void;
}

/** Returns what plays after the video on the Screen: none when it stops there, and while it loads. */
export function useUpNext(onFailed: (message: string) => void): UpNextVideo[] {
  const {t} = useTranslation('core');
  const formatRuntime = useFormatRuntime();
  const {data: playing} = useQuery(remotePlaybackQuery);
  const {data: upNext} = useQuery(upNextQuery(playing?.media_file_id));
  const send = useSendCommand(onFailed);
  if (!playing || upNext === undefined) {
    return [];
  }

  const numberedPart = (number: number) => t($ => $.core.player.part, {number});
  return upNext.map(item => {
    const isEpisode = episodesCode(item.media) !== null;
    const episode = isEpisode ? mediaSubtitle(item.media, item.parts, numberedPart) : null;
    return {
      id: item.media_file_id,
      title: playingTitles(playing.content.title, item, numberedPart).title,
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
