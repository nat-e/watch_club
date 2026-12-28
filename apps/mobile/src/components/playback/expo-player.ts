/**
 * The mobile Player's video as its Screen drives it: expo-video, whose two native players each have
 * their own ways, which this hides.
 */
import type {PlayingTracks, TrackChoice} from '@watchclub/api';
import type {StreamChoices} from '@watchclub/core/playback/player';
import type {ScreenPlayer} from '@watchclub/core/playback-sessions/screen';
import type {SubtitleTrack, VideoPlayer, VideoPlayerStatus} from 'expo-video';
import {
  type AvailableTracks,
  type CurrentTracks,
  type PlayingTrackNames,
  playingTrackNames,
  subtitlesToSwitchTo,
  trackLabel,
} from '@/components/playback/tracks';

/** The seconds a video can be from where it was moved to, before its position counts again */
const MOVE_TOLERANCE_SECONDS = 2;

/** The tracks of a video that hasn't loaded */
const NO_TRACKS: AvailableTracks = {audio: [], subtitles: []};

/** The player of one load of a stream: after an error, the Player makes another one. */
export interface ExpoPlayer extends ScreenPlayer {
  /**
   * Plays the video once it's ready, and tells what it does. Returns the function that stops telling: the
   * video itself ends once it's released
   */
  start: (listener: ExpoPlayerListener) => () => void;
  /** Returns whether the video stays on its last picture, as the Player didn't move on: see `onEnded` */
  hasEnded: () => boolean;
  /**
   * Returns the tracks that the video offers, or none until it loads. It's the same object until they
   * change, as `useSyncExternalStore` needs, and `onChange` tells when they do
   */
  availableTracks: () => AvailableTracks;
  /** Returns the names of the tracks that play, forced subtitles included */
  playingTrackNames: () => PlayingTrackNames;
}

/** The load of a stream. */
interface StreamLoad {
  stream: StreamChoices;
  /** The second it starts at */
  startAt: number;
  /** The ones it starts on: the stream's, or those that played before an error */
  tracks: PlayingTracks;
  /** Whether it stays paused once it loaded */
  startsPaused: boolean;
}

/** The Player's side of its video, which tells it what happens. */
interface ExpoPlayerListener {
  /** Takes the position, in seconds, every second as it plays */
  onTimeUpdate: (seconds: number) => void;
  /** Takes the position that it moves to at once, as the video only says so once it plays from there */
  onSeek: (seconds: number) => void;
  onReady: () => void;
  onPlayingChange: (isPlaying: boolean) => void;
  /** Returns whether the Player stays on the ended video, rather than move on */
  onEnded: () => boolean;
  onFailed: () => void;
}

/**
 * Returns the player that drives this video. Call it as soon as the video is created, before anything
 * asynchronous: the video says its tracks only once, when it loads them.
 */
export function createExpoPlayer(
  video: VideoPlayer,
  {stream, startAt, tracks, startsPaused}: StreamLoad,
): ExpoPlayer {
  const listeners = new Set<() => void>();
  let listener: ExpoPlayerListener | null = null;
  let isReady = false;
  let availableTracks = NO_TRACKS;
  // Its subtitles would read as off until then
  let hasPickedSubtitles = false;
  // The ones it picked, until the video says that they show: the iPhone's takes a moment
  let pickedSubtitles: SubtitleTrack | null = null;
  let hasEnded = false;
  // What it does once it stops loading, as it then says that it isn't playing
  let staysPaused = startsPaused;
  // The second to start at, then the one it was moved to, until it's there: it can first say where it
  // still is
  let movingTo: number | null = startAt;

  function handleChange() {
    for (const onChange of listeners) {
      onChange();
    }
  }

  function moveTo(seconds: number) {
    movingTo = seconds;
    // Not before: on Android, a jump while the video decoder starts can leave a black screen that never
    // plays
    if (isReady) {
      video.currentTime = seconds;
    }
  }

  function handleStatus(status: VideoPlayerStatus) {
    if (status === 'error') {
      listener?.onFailed();
      return;
    }
    if (status === 'readyToPlay') {
      if (isReady) {
        movingTo = null;
      } else {
        isReady = true;
        // The User can have moved it as it loaded
        moveTo(movingTo ?? startAt);
        if (!staysPaused) {
          video.play();
        }
        listener?.onReady();
      }
    }
    handleChange();
  }

  function currentTracks(): CurrentTracks {
    return {audio: video.audioTrack, subtitles: video.subtitleTrack};
  }

  /**
   * Picks the tracks that the video starts on, once it has loaded them and the Player has started it. The
   * video itself starts on the stream's default Audio Track, but on Android, not on its default subtitles.
   */
  function pickStartingTracks() {
    if (hasPickedSubtitles || listener === null || availableTracks === NO_TRACKS) {
      return;
    }
    hasPickedSubtitles = true;

    const name = nameOf(stream.textTracks, tracks.text_track_id);
    const picked = availableTracks.subtitles.find(track => trackLabel(track) === name);
    pickedSubtitles = picked ?? null;
    video.subtitleTrack = pickedSubtitles;

    // After the subtitles: once it's picked, Android's video also says which subtitles show, and if none
    // did yet, the forced ones would replace those picked
    if (tracks.audio_track_id !== stream.startingTracks.audio_track_id) {
      pickAudio(tracks.audio_track_id);
    }
    if (picked === undefined) {
      showForcedSubtitles({subtitles: null});
    }
  }

  function pickAudio(trackId: string | null) {
    const name = nameOf(stream.audioTracks, trackId);
    const picked = availableTracks.audio.find(track => trackLabel(track) === name);
    if (picked !== undefined) {
      video.audioTrack = picked;
    }
  }

  /**
   * Shows the forced subtitles of the audio while subtitles are off, whatever the phone's own player does
   * with them.
   */
  function showForcedSubtitles(changed: Partial<CurrentTracks>) {
    // Before, it picks those of the start
    if (!hasPickedSubtitles) {
      return;
    }
    const subtitles = pickedSubtitles ?? video.subtitleTrack;
    const current: CurrentTracks = {...currentTracks(), subtitles, ...changed};
    const track = subtitlesToSwitchTo(stream.audioTracks, current, availableTracks);
    if (track !== undefined) {
      video.subtitleTrack = track;
    }
  }

  /** Does what the events would have, for a video that loaded before `start` listened to it. */
  function catchUp() {
    pickStartingTracks();
    if (video.status !== 'readyToPlay' || !isReady) {
      handleStatus(video.status);
    }
  }

  function pause() {
    staysPaused = true;
    video.pause();
    handleChange();
  }

  function isPaused(): boolean {
    // While it loads, it isn't playing, even when nobody paused it. Android's player goes idle at the end
    return hasEnded || (video.status === 'readyToPlay' ? !video.playing : staysPaused);
  }

  // From now on, rather than from `start`, as the video can load before. It comes once per load, even
  // without subtitles, and its lists are copies. The video's own are never read: each time that a track
  // is picked, Android empties them and fills them again on another thread, so that a read can throw, or
  // miss some.
  // TODO: read the video's lists once expo-video gives JavaScript copies of them. Expo has no issue for it
  // yet
  video.addListener('sourceLoad', loaded => {
    // The iPhone's player also sends it for a load that failed, without a duration
    if (loaded.duration > 0) {
      availableTracks = {
        audio: loaded.availableAudioTracks,
        subtitles: loaded.availableSubtitleTracks,
      };
      pickStartingTracks();
      handleChange();
    }
  });

  return {
    start: startedListener => {
      listener = startedListener;
      const subscriptions = [
        // Its own status, as the iPhone's player can send the event just before its `status` changes
        video.addListener('statusChange', ({status}) => {
          handleStatus(status);
        }),
        video.addListener('timeUpdate', ({currentTime}) => {
          const isMoving =
            movingTo !== null && Math.abs(currentTime - movingTo) > MOVE_TOLERANCE_SECONDS;
          if (isReady && !isMoving) {
            movingTo = null;
            startedListener.onTimeUpdate(currentTime);
          }
          handleChange();
        }),
        video.addListener('playingChange', ({isPlaying}) => {
          if (video.status === 'readyToPlay') {
            staysPaused = !isPlaying;
          }
          startedListener.onPlayingChange(isPlaying);
          handleChange();
        }),
        video.addListener('playToEnd', () => {
          hasEnded = startedListener.onEnded();
          if (hasEnded) {
            // Android's player still wants to play, and would after a jump back
            pause();
          }
        }),
        video.addListener('audioTrackChange', ({audioTrack}) => {
          showForcedSubtitles({audio: audioTrack});
          handleChange();
        }),
        video.addListener('subtitleTrackChange', ({subtitleTrack}) => {
          pickedSubtitles = null;
          showForcedSubtitles({subtitles: subtitleTrack});
          handleChange();
        }),
      ];
      catchUp();
      return () => {
        for (const subscription of subscriptions) {
          subscription.remove();
        }
        listener = null;
      };
    },

    hasEnded: () => hasEnded,
    availableTracks: () => availableTracks,
    playingTrackNames: () => playingTrackNames(currentTracks(), availableTracks),
    shown: () => {
      if (!isReady || !hasPickedSubtitles || video.status === 'error') {
        return null;
      }
      return {
        // biome-ignore-start lint/style/useNamingConvention: the API's fields are snake_case
        snapshot: {
          media_file_id: stream.mediaFileId,
          position_seconds: Math.max(movingTo ?? video.currentTime, 0),
          is_paused: isPaused(),
          tracks: playingTracksByName(stream, playingTrackNames(currentTracks(), availableTracks)),
          // It always plays in Auto
          quality: null,
        },
        audio_tracks: stream.audioTracks,
        text_tracks: stream.textTracks,
        // biome-ignore-end lint/style/useNamingConvention: the API's fields are snake_case
        qualities: [],
      };
    },
    onChange: onChange => {
      listeners.add(onChange);
      return () => {
        listeners.delete(onChange);
      };
    },

    play: () => {
      staysPaused = false;
      if (hasEnded) {
        // A finished video doesn't start over by itself
        hasEnded = false;
        moveTo(0);
        listener?.onSeek(0);
      }
      if (isReady) {
        video.play();
      }
      // The video says nothing while it's stalled
      handleChange();
    },
    pause,
    seek: seconds => {
      // Forward stops at the end, where the video still has nothing left to play
      if (seconds < video.duration) {
        hasEnded = false;
      }
      moveTo(seconds);
      listener?.onSeek(seconds);
      handleChange();
    },
    pickAudio,
    pickSubtitles: trackId => {
      if (trackId === null) {
        video.subtitleTrack = null;
        return;
      }
      const name = nameOf(stream.textTracks, trackId);
      const picked = availableTracks.subtitles.find(track => trackLabel(track) === name);
      if (picked !== undefined) {
        video.subtitleTrack = picked;
      }
    },
    pickQuality: () => undefined,
  };
}

/** Returns the name that the server gave the track, which its player has too, unlike its ID. */
function nameOf(tracks: readonly TrackChoice[], trackId: string | null): string | undefined {
  return tracks.find(({id}) => id === trackId)?.name;
}

/**
 * Returns the IDs of the tracks that play, from their names. The iPhone's player doesn't name the only
 * Audio Track of a video: it's then the one that the stream starts on. Another one that the server
 * didn't name so is null, such as an Audio Track without a language. So are the forced subtitles, which
 * show while subtitles are off.
 */
function playingTracksByName(
  {audioTracks, textTracks, startingTracks}: StreamChoices,
  {audio, subtitles}: PlayingTrackNames,
): PlayingTracks {
  const playingAudioId = audioTracks.find(({name}) => name === audio)?.id ?? null;
  return {
    // biome-ignore-start lint/style/useNamingConvention: the API's fields are snake_case
    audio_track_id: audio === null ? startingTracks.audio_track_id : playingAudioId,
    text_track_id: textTracks.find(({name}) => name === subtitles)?.id ?? null,
    // biome-ignore-end lint/style/useNamingConvention: the API's fields are snake_case
  };
}
