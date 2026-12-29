/**
 * The Chromecast's video as its Screen drives it: Google's framework (CAF), which draws the titles, the
 * picture and the loading.
 */
import type {Locale, Playback, PlayingTracks, TrackChoice} from '@watchclub/api';
import {mediaSubtitle} from '@watchclub/core/playback/titles';
import type {ScreenPlayer} from '@watchclub/core/playback-sessions/screen';
import type {PlayerManager} from 'chromecast-caf-receiver/cast.framework';
import type {ErrorEvent, MediaFinishedEvent} from 'chromecast-caf-receiver/cast.framework.events';
import type {LoadRequestData, Track} from 'chromecast-caf-receiver/cast.framework.messages';

/** The seconds a video can start away from where it should, before the TV moves it there */
const START_TOLERANCE_SECONDS = 1;

/**
 * The word for a Part without a name, before its number. The TV only needs this one, so its code
 * leaves out the translations of the apps
 */
const PART_BY_LOCALE: Record<Locale, string> = {
  'en-US': 'Part',
  'fr-FR': 'Partie',
  'pl-PL': 'Część',
};

/** The place a video plays from, in the Media File. */
export interface Place {
  positionSeconds: number;
  isPaused: boolean;
}

/** The player of a Chromecast, until `dispose`. */
export interface CafPlayer extends ScreenPlayer {
  /** Plays the Media File, in the Quality picked last if it has it, else in Auto */
  load: (playback: Playback, start: Place) => void;
  /** Also picks it for the Media Files that load next, even when nothing plays yet */
  pickQuality: ScreenPlayer['pickQuality'];
  dispose: () => void;
}

/** The Screen's side of the player, which tells it what happens, beside what it shows. */
interface CafListener {
  /** The video played to its end, at this second */
  onEnded: (positionSeconds: number) => void;
  /** The video failed, with CAF's codes: an error that's fatal stopped it */
  onFailed: (error: string, isFatal: boolean) => void;
}

/** The video that CAF loads, then plays. */
interface Video {
  playback: Playback;
  /** The place it starts from, which moves with what the User does until it's there */
  start: Place;
  /** The tracks to show once CAF knows them */
  tracks: PlayingTracks;
  /**
   * `loading` until CAF knows its tracks, then `starting` while it moves to its start, as CAF can
   * begin a few seconds early, then `playing`, paused or not. `failed` after an error, until the User
   * presses Play
   */
  status: 'loading' | 'starting' | 'playing' | 'failed' | 'ended';
}

/** Returns the player of the Chromecast, which plays the streams of the Instance at this address. */
export function createCafPlayer(
  manager: PlayerManager,
  instanceUrl: string,
  {onEnded, onFailed}: CafListener,
): CafPlayer {
  const {DetailedErrorCode, EndedReason, ErrorSeverity, EventType} = cast.framework.events;
  const {PlayerState} = cast.framework.messages;
  const listeners = new Set<() => void>();
  let video: Video | null = null;
  // It stays for the next Media Files, even once one doesn't have it
  let pickedQuality: string | null = null;

  function handleChange() {
    for (const listener of listeners) {
      listener();
    }
  }

  async function loadVideo(loaded: Video) {
    video = loaded;
    try {
      await manager.load(loadRequest(instanceUrl, loaded, playingQuality(loaded)));
    } catch {
      // It failed, which CAF's error event says, or another load replaced it
      return;
    }
    // Another one replaced it, or it's the same one again
    if (video !== loaded) {
      return;
    }

    const {start} = loaded;
    if (Math.abs(manager.getCurrentTimeSec() - start.positionSeconds) > START_TOLERANCE_SECONDS) {
      loaded.status = 'starting';
      manager.seek(start.positionSeconds);
    } else {
      loaded.status = 'playing';
    }
    // The User can have pressed either since the load
    if (start.isPaused !== isPausedInCaf()) {
      playOrPause(start.isPaused);
    }
    showTracks(loaded);
    handleChange();
  }

  /** Loads the video again from this place. */
  function reload(reloaded: Video, start: Place) {
    void loadVideo({...reloaded, start, tracks: tracksOf(reloaded), status: 'loading'});
  }

  /** Returns the Quality picked when the video has it, or null for Auto. */
  function playingQuality({playback}: Video): string | null {
    return hasQuality(playback, pickedQuality) ? pickedQuality : null;
  }

  function isPausedInCaf(): boolean {
    return manager.getPlayerState() === PlayerState.PAUSED;
  }

  function playOrPause(isPaused: boolean) {
    if (isPaused) {
      manager.pause();
    } else {
      manager.play();
    }
  }

  /** Returns where the video is, or where it starts until it's there. */
  function currentPlace({status, start}: Video): Place {
    return status === 'playing'
      ? {positionSeconds: manager.getCurrentTimeSec(), isPaused: isPausedInCaf()}
      : start;
  }

  /** Returns the tracks that CAF plays, or will play once it knows them. */
  function tracksOf({playback, status, tracks}: Video): PlayingTracks {
    if (status !== 'playing') {
      return tracks;
    }
    const audioManager = manager.getAudioTracksManager();
    const textManager = manager.getTextTracksManager();
    // biome-ignore-start lint/style/useNamingConvention: the API's fields are snake_case
    return {
      audio_track_id: serverTrackId(
        audioManager,
        playback.audio_tracks,
        audioManager.getActiveId(),
      ),
      text_track_id: serverTrackId(
        textManager,
        playback.text_tracks,
        textManager.getActiveIds()[0],
      ),
    };
    // biome-ignore-end lint/style/useNamingConvention: the API's fields are snake_case
  }

  /** Has CAF play the tracks of the video, Off included: it picks some by itself for each video. */
  function showTracks({playback, tracks}: Video) {
    const audioManager = manager.getAudioTracksManager();
    const audioTrackId = cafTrackId(audioManager, playback.audio_tracks, tracks.audio_track_id);
    if (audioTrackId !== undefined && audioTrackId !== audioManager.getActiveId()) {
      audioManager.setActiveById(audioTrackId);
    }

    const textManager = manager.getTextTracksManager();
    const textTrackId = cafTrackId(textManager, playback.text_tracks, tracks.text_track_id);
    textManager.setActiveByIds(textTrackId === undefined ? [] : [textTrackId]);
  }

  function pickTracks(picked: Partial<PlayingTracks>) {
    if (video === null) {
      return;
    }
    video.tracks = {...tracksOf(video), ...picked};
    if (video.status === 'playing' || video.status === 'starting') {
      showTracks(video);
    }
    handleChange();
  }

  function handlePlayOrPause() {
    if (video?.status === 'starting') {
      video.start.isPaused = isPausedInCaf();
    }
    handleChange();
  }

  function handleSeeked() {
    if (video?.status === 'starting') {
      video.status = 'playing';
    }
    handleChange();
  }

  function handleFinished({currentMediaTime, endedReason}: MediaFinishedEvent) {
    // It also finishes when another video replaces it, or when it fails
    if (video !== null && endedReason === EndedReason.END_OF_STREAM) {
      video.status = 'ended';
      onEnded(currentMediaTime ?? 0);
    }
  }

  function handleError({detailedErrorCode, reason, severity, error}: ErrorEvent) {
    // Another video replaced one that was loading
    if (detailedErrorCode === DetailedErrorCode.LOAD_INTERRUPTED) {
      return;
    }

    const isFatal = severity === ErrorSeverity.CRITICAL;
    // The rest of the error can have a URL, which holds a token
    const shakaCode: unknown = error?.shakaErrorCode;
    const codes = [detailedErrorCode, reason, typeof shakaCode === 'number' ? shakaCode : null];
    onFailed(codes.filter(code => code !== null && code !== undefined).join(' '), isFatal);

    if (isFatal && video !== null) {
      video.start = {...currentPlace(video), isPaused: true};
      video.tracks = tracksOf(video);
      video.status = 'failed';
      handleChange();
    }
  }

  manager.addEventListener(EventType.PLAY, handlePlayOrPause);
  manager.addEventListener(EventType.PAUSE, handlePlayOrPause);
  manager.addEventListener(EventType.TIME_UPDATE, handleChange);
  manager.addEventListener(EventType.SEEKED, handleSeeked);
  manager.addEventListener(EventType.MEDIA_FINISHED, handleFinished);
  manager.addEventListener(EventType.ERROR, handleError);

  return {
    load: (playback, start) => {
      void loadVideo({
        playback,
        start,
        tracks: playback.starting_tracks,
        status: 'loading',
      });
    },
    shown: () => {
      if (video === null || (video.status !== 'playing' && video.status !== 'failed')) {
        return null;
      }
      const {playback} = video;
      const {positionSeconds, isPaused} = currentPlace(video);
      return {
        // biome-ignore-start lint/style/useNamingConvention: the API's fields are snake_case
        snapshot: {
          media_file_id: playback.media_file_id,
          // CAF can start a little before 0
          position_seconds: Math.max(positionSeconds, 0),
          is_paused: isPaused,
          tracks: tracksOf(video),
          quality: playingQuality(video),
        },
        audio_tracks: playback.audio_tracks,
        text_tracks: playback.text_tracks,
        // biome-ignore-end lint/style/useNamingConvention: the API's fields are snake_case
        qualities: playback.qualities,
      };
    },
    onChange: listener => {
      listeners.add(listener);
      return () => {
        listeners.delete(listener);
      };
    },
    play: () => {
      if (video?.status === 'failed') {
        reload(video, {...video.start, isPaused: false});
      } else if (video?.status === 'loading') {
        video.start.isPaused = false;
      } else {
        manager.play();
      }
    },
    pause: () => {
      if (video?.status === 'loading') {
        video.start.isPaused = true;
      } else {
        manager.pause();
      }
    },
    seek: positionSeconds => {
      if (video !== null) {
        video.start.positionSeconds = positionSeconds;
      }
      if (video?.status === 'playing' || video?.status === 'starting') {
        manager.seek(positionSeconds);
      }
    },
    pickAudio: trackId => {
      if (video?.playback.audio_tracks.some(({id}) => id === trackId)) {
        // biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
        pickTracks({audio_track_id: trackId});
      }
    },
    pickSubtitles: trackId => {
      if (trackId === null || video?.playback.text_tracks.some(({id}) => id === trackId)) {
        // biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
        pickTracks({text_track_id: trackId});
      }
    },
    // CAF can't be told to play one: only a playlist that lists it alone does
    pickQuality: name => {
      if (video === null) {
        pickedQuality = name;
        return;
      }
      if (name !== null && !hasQuality(video.playback, name)) {
        return;
      }
      const lastQuality = playingQuality(video);
      pickedQuality = name;
      if (name !== lastQuality) {
        reload(video, currentPlace(video));
      }
    },
    dispose: () => {
      manager.removeEventListener(EventType.PLAY, handlePlayOrPause);
      manager.removeEventListener(EventType.PAUSE, handlePlayOrPause);
      manager.removeEventListener(EventType.TIME_UPDATE, handleChange);
      manager.removeEventListener(EventType.SEEKED, handleSeeked);
      manager.removeEventListener(EventType.MEDIA_FINISHED, handleFinished);
      manager.removeEventListener(EventType.ERROR, handleError);
      listeners.clear();
      // A load on its way then does nothing more
      video = null;
    },
  };
}

/** Returns whether the Media File has the Quality with this name. */
function hasQuality({qualities}: Playback, name: string | null): boolean {
  return qualities.some(quality => quality.name === name);
}

/** The tracks of a kind, as CAF knows them. */
interface CafTracks {
  getTracks: () => Track[];
}

/** Returns CAF's IDs of its tracks. Sorted, they're in the master playlist's order, as the server's are. */
function sortedCafIds(tracks: CafTracks): number[] {
  return tracks
    .getTracks()
    .map(track => track.trackId)
    .sort((a, b) => a - b);
}

/** Returns the ID that CAF gives the server's track, or undefined for none, such as Off. */
function cafTrackId(
  cafTracks: CafTracks,
  serverTracks: readonly TrackChoice[],
  trackId: string | null,
): number | undefined {
  return sortedCafIds(cafTracks)[serverTracks.findIndex(track => track.id === trackId)];
}

/** Returns the ID that the server gives CAF's track with this ID, or null without one, such as Off. */
function serverTrackId(
  cafTracks: CafTracks,
  serverTracks: readonly TrackChoice[],
  // CAF has none active as null or as nothing at all
  trackId: number | null = null,
): string | null {
  const index = trackId === null ? -1 : sortedCafIds(cafTracks).indexOf(trackId);
  return serverTracks[index]?.id ?? null;
}

/** Returns CAF's request to load the Instance's video in this Quality, with what it shows meanwhile. */
function loadRequest(
  instanceUrl: string,
  {playback, start}: Video,
  quality: string | null,
): LoadRequestData {
  const {messages} = cast.framework;
  const numberedPart = (number: number) => `${PART_BY_LOCALE[playback.locale]} ${number}`;

  const metadata = new messages.GenericMediaMetadata();
  metadata.title = playback.content.title;
  metadata.subtitle = mediaSubtitle(playback.media, playback.parts, numberedPart) ?? undefined;
  // The widest, for a TV's screen
  metadata.images = (playback.image ?? []).slice(-1).map(source => new messages.Image(source.url));

  const url = new URL(playback.stream_url, instanceUrl);
  if (quality !== null) {
    url.searchParams.set('quality', quality);
  }
  const media = new messages.MediaInformation();
  media.contentId = url.href;
  media.contentUrl = url.href;
  media.contentType = 'application/x-mpegurl';
  media.metadata = metadata;

  const request = new messages.LoadRequestData();
  request.media = media;
  request.currentTime = start.positionSeconds;
  request.autoplay = !start.isPaused;
  return request;
}
