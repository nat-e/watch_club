import type {AudioTrackChoice} from '@watchclub/api';
import {isForcedSubtitles, subtitlesToShow} from '@watchclub/core/playback/forced-subtitles';
import type {AudioTrack, SubtitleTrack} from 'expo-video';

/**
 * The tracks that a video offers. The names aren't expo-video's, so that its video can't pass for them:
 * see `createExpoPlayer`.
 */
export interface AvailableTracks {
  readonly audio: readonly AudioTrack[];
  readonly subtitles: readonly SubtitleTrack[];
}

/** The tracks that a video is on, as its player says. */
export interface CurrentTracks {
  /** The Audio Track, or null when the player doesn't say: see `playingAudioTrack` */
  readonly audio: AudioTrack | null;
  /** The subtitles that show, or null without */
  readonly subtitles: SubtitleTrack | null;
}

/** Returns the Audio Track that plays, or null while the video loads, and without sound. */
export function playingAudioTrack(
  currentAudio: AudioTrack | null,
  availableAudio: readonly AudioTrack[],
): AudioTrack | null {
  // Android says nothing of the Audio Track it started on: the stream's default
  return currentAudio ?? availableAudio.find(track => track.isDefault) ?? null;
}

/** The names of the tracks that play, as `trackLabel` gives them, or null without. */
export interface PlayingTrackNames {
  audio: string | null;
  subtitles: string | null;
}

/** Returns the names of the tracks that play. */
export function playingTrackNames(
  current: CurrentTracks,
  available: AvailableTracks,
): PlayingTrackNames {
  const audioTrack = playingAudioTrack(current.audio, available.audio);
  return {
    audio: audioTrack && trackLabel(audioTrack),
    subtitles: current.subtitles && trackLabel(current.subtitles),
  };
}

/** Returns the subtitles that the User can pick: the player also lists the forced ones. */
export function pickableSubtitles(
  audioTracks: readonly AudioTrackChoice[],
  subtitleTracks: readonly SubtitleTrack[],
): SubtitleTrack[] {
  return subtitleTracks.filter(track => !isForcedSubtitles(audioTracks, trackLabel(track)));
}

/**
 * Returns the subtitles that the player has to show in place of its own, or null for none: while
 * they're off, the forced ones of the audio that plays. Undefined when it shows the right ones.
 */
export function subtitlesToSwitchTo(
  audioTracks: readonly AudioTrackChoice[],
  current: CurrentTracks,
  available: AvailableTracks,
): SubtitleTrack | null | undefined {
  const names = playingTrackNames(current, available);
  const wanted = subtitlesToShow(audioTracks, names);
  if (wanted === names.subtitles) {
    return undefined;
  }
  const track = available.subtitles.find(subtitles => trackLabel(subtitles) === wanted) ?? null;
  // The player doesn't have them, and shows none already
  return track === null && names.subtitles === null ? undefined : track;
}

/** Returns the track's name in the stream, in the User's language, else the platform's name for it. */
export function trackLabel({label, name}: AudioTrack | SubtitleTrack): string {
  return name ?? label;
}
