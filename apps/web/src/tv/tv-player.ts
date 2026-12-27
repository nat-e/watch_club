/**
 * The TV's player: plays what the server says with Google's framework (CAF), which draws the titles,
 * the picture and the loading, and reports what it does.
 */
import type {Locale, ScreenPlayback, TrackChoice, TvMessage, TvReport} from '@watchclub/api';
import {forcedSubtitles} from '@watchclub/core/playback/forced-subtitles';
import {mediaSubtitle} from '@watchclub/core/playback/titles';
import type {PlayerManager} from 'chromecast-caf-receiver/cast.framework';
import type {ErrorEvent, MediaFinishedEvent} from 'chromecast-caf-receiver/cast.framework.events';
import type {LoadRequestData, Track} from 'chromecast-caf-receiver/cast.framework.messages';
import type {Instruction} from '@/lib/screen-connection';

/** The time between two reports of the TV's position, paused or not */
const REPORT_EVERY_MS = 10_000;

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

/** The TV's player, until `dispose`. */
export interface TvPlayer {
  follow: (instruction: Instruction<TvMessage>) => void;
  dispose: () => void;
}

/** The server's instruction to play a video. */
type PlayInstruction = Extract<TvMessage, {kind: 'state'}>;

/** The place a video plays from, in the Media File. */
interface Place {
  positionSeconds: number;
  isPaused: boolean;
}

/** The video that CAF loads, then plays. */
interface Video {
  mediaFileId: string;
  start: Place;
  /**
   * `loading` until CAF knows its tracks, then `starting` while it moves to its start, as CAF can
   * begin a few seconds early, then `playing`, paused or not, and `ended`
   */
  status: 'loading' | 'starting' | 'playing' | 'ended';
}

/** Returns the player of the TV, which calls `onReport` with what it does. */
export function createTvPlayer(
  manager: PlayerManager,
  origin: string,
  onReport: (report: TvReport) => void,
): TvPlayer {
  const {DetailedErrorCode, EndedReason, ErrorSeverity, EventType} = cast.framework.events;
  const {PlayerState} = cast.framework.messages;
  let playback: ScreenPlayback | null = null;
  let video: Video | null = null;

  /** Plays what the server says, which it repeats when the TV connects again. */
  function play(instruction: PlayInstruction) {
    const last = playback;
    playback = instruction.playback;

    if (last?.media_file_id !== playback.media_file_id) {
      const {position_seconds: positionSeconds, is_paused: isPaused} = playback;
      void loadVideo(instruction, {positionSeconds, isPaused});
    } else if (last.quality !== playback.quality || !hasSameTextTracks(last, playback)) {
      // CAF can't follow these by itself: only the new playlist has the Quality picked, or the new
      // Text Tracks in their order, which `showTracks` finds them by
      void loadVideo(instruction, currentPlace() ?? {positionSeconds: 0, isPaused: false});
    } else {
      showTracks();
    }
  }

  async function loadVideo(instruction: PlayInstruction, start: Place) {
    const loaded: Video = {
      mediaFileId: instruction.playback.media_file_id,
      start,
      status: 'loading',
    };
    video = loaded;
    try {
      await manager.load(loadRequest(instruction, origin, start));
    } catch {
      // It failed, which CAF's error event reports, or another load replaced it
      return;
    }
    if (video !== loaded) {
      return;
    }

    const distanceToStart = Math.abs(manager.getCurrentTimeSec() - start.positionSeconds);
    if (distanceToStart > START_TOLERANCE_SECONDS) {
      video.status = 'starting';
      manager.seek(start.positionSeconds);
    } else {
      video.status = 'playing';
    }
    showTracks();
    report();
  }

  /** Returns where the video is, or where it starts until it's there. */
  function currentPlace(): Place | null {
    if (video === null || video.status === 'loading' || video.status === 'starting') {
      return video?.start ?? null;
    }
    return placeInPlayer();
  }

  /** Returns where CAF is in the video it plays. */
  function placeInPlayer(): Place {
    return {
      positionSeconds: manager.getCurrentTimeSec(),
      isPaused: manager.getPlayerState() === PlayerState.PAUSED,
    };
  }

  /**
   * Has CAF play the tracks the server says, or with subtitles off, the forced ones of the audio, if
   * any: it picks some by itself for each video.
   * Sorted by ID, its tracks are in the master playlist's order, as the server's are.
   */
  function showTracks() {
    if (playback === null || video === null || video.status === 'loading') {
      return;
    }

    const audioManager = manager.getAudioTracksManager();
    const audioTrackId = matchingTrackId(
      audioManager.getTracks(),
      playback.audio_tracks,
      playback.audio_track_id,
    );
    if (audioTrackId !== undefined && audioTrackId !== audioManager.getActiveId()) {
      audioManager.setActiveById(audioTrackId);
    }

    const textManager = manager.getTextTracksManager();
    const textTrackId = matchingTrackId(
      textManager.getTracks(),
      listedTextTracks(playback),
      shownTextTrackId(playback),
    );
    textManager.setActiveByIds(textTrackId === undefined ? [] : [textTrackId]);
  }

  /**
   * Reports where the video is once it's playing from its start, or that it ended. It repeats the
   * latter until the server says what plays next, in case the connection is lost.
   */
  function report() {
    // biome-ignore-start lint/style/useNamingConvention: the API's fields are snake_case
    if (video?.status === 'ended') {
      onReport({kind: 'ended', media_file_id: video.mediaFileId});
    } else if (video?.status === 'playing') {
      const {positionSeconds, isPaused} = placeInPlayer();
      onReport({
        kind: 'position',
        media_file_id: video.mediaFileId,
        position_seconds: positionSeconds,
        is_paused: isPaused,
      });
    }
    // biome-ignore-end lint/style/useNamingConvention: the API's fields are snake_case
  }

  function handleSeeked() {
    if (video?.status === 'starting') {
      video.status = 'playing';
    }
    report();
  }

  function handleFinished({endedReason}: MediaFinishedEvent) {
    // It also finishes when another video replaces it, or when it fails
    if (video !== null && endedReason === EndedReason.END_OF_STREAM) {
      video.status = 'ended';
      report();
    }
  }

  function handleError(event: ErrorEvent) {
    // Another video replaced one that was loading
    if (event.detailedErrorCode === DetailedErrorCode.LOAD_INTERRUPTED) {
      return;
    }
    const shakaCode: unknown = event.error?.shakaErrorCode;
    onReport({
      kind: 'error',
      code: event.detailedErrorCode ?? null,
      reason: event.reason ?? null,
      // biome-ignore-start lint/style/useNamingConvention: the API's fields are snake_case
      shaka_code: typeof shakaCode === 'number' ? shakaCode : null,
      is_fatal: event.severity === ErrorSeverity.CRITICAL,
      // biome-ignore-end lint/style/useNamingConvention: the API's fields are snake_case
    });
  }

  manager.addEventListener(EventType.PLAY, report);
  manager.addEventListener(EventType.PAUSE, report);
  manager.addEventListener(EventType.SEEKED, handleSeeked);
  manager.addEventListener(EventType.MEDIA_FINISHED, handleFinished);
  manager.addEventListener(EventType.ERROR, handleError);
  const reportTimer = setInterval(report, REPORT_EVERY_MS);

  return {
    follow: instruction => {
      switch (instruction.kind) {
        case 'state':
          play(instruction);
          break;
        case 'play':
          manager.play();
          break;
        case 'pause':
          manager.pause();
          break;
        case 'seek':
          manager.seek(instruction.position_seconds);
          break;
      }
    },
    dispose: () => {
      clearInterval(reportTimer);
      manager.removeEventListener(EventType.PLAY, report);
      manager.removeEventListener(EventType.PAUSE, report);
      manager.removeEventListener(EventType.SEEKED, handleSeeked);
      manager.removeEventListener(EventType.MEDIA_FINISHED, handleFinished);
      manager.removeEventListener(EventType.ERROR, handleError);
      // A load on its way then does nothing more
      video = null;
    },
  };
}

/** Returns the Text Tracks of the master playlist, in its order: those to pick, then the forced ones. */
function listedTextTracks(playback: ScreenPlayback): TrackChoice[] {
  return [...playback.text_tracks, ...forcedSubtitles(playback.audio_tracks)];
}

/** Returns the ID of the Text Track to show: the one picked, else the forced one of the audio. */
function shownTextTrackId(playback: ScreenPlayback): string | null {
  const audioTrack = playback.audio_tracks.find(track => track.id === playback.audio_track_id);
  return playback.text_track_id ?? audioTrack?.forced_text_track?.id ?? null;
}

/** Returns whether both list the same Text Tracks, in the same order, whatever their names. */
function hasSameTextTracks(last: ScreenPlayback, next: ScreenPlayback): boolean {
  const lastTracks = listedTextTracks(last);
  const nextTracks = listedTextTracks(next);
  return (
    lastTracks.length === nextTracks.length &&
    lastTracks.every((track, index) => track.id === nextTracks[index]?.id)
  );
}

/** Returns the ID that CAF gives the server's track, or undefined for none, such as Off. */
function matchingTrackId(
  cafTracks: Track[],
  serverTracks: readonly TrackChoice[],
  trackId: string | null,
): number | undefined {
  const index = serverTracks.findIndex(track => track.id === trackId);
  const cafTrackIds = cafTracks.map(track => track.trackId).sort((a, b) => a - b);
  return cafTrackIds[index];
}

/** Returns CAF's request to load the video, with what it shows meanwhile. */
function loadRequest(
  {stream_url, playback, locale}: PlayInstruction,
  origin: string,
  start: Place,
): LoadRequestData {
  const {messages} = cast.framework;
  const numberedPart = (number: number) => `${PART_BY_LOCALE[locale]} ${number}`;

  const metadata = new messages.GenericMediaMetadata();
  metadata.title = playback.content.title;
  metadata.subtitle = mediaSubtitle(playback.media, playback.parts, numberedPart) ?? undefined;
  // The widest, for a TV's screen
  metadata.images = (playback.image ?? []).slice(-1).map(source => new messages.Image(source.url));

  const media = new messages.MediaInformation();
  media.contentId = new URL(stream_url, origin).href;
  media.contentUrl = media.contentId;
  media.contentType = 'application/x-mpegurl';
  media.metadata = metadata;

  const request = new messages.LoadRequestData();
  request.media = media;
  request.currentTime = start.positionSeconds;
  request.autoplay = !start.isPaused;
  return request;
}
