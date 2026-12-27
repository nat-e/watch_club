/**
 * The forced subtitles, which translate what the audio's language doesn't cover, such as signs. No menu
 * offers them: they show by themselves while subtitles are off, in the language of the audio. The Players
 * keep to that with `subtitlesToShow`, each time that their audio or their subtitles change. A TV does it
 * by itself.
 */
import type {AudioTrackChoice, ScreenPlayback, TrackChoice} from '@watchclub/api';

/** Returns whether one of these Audio Tracks has forced subtitles. */
export function hasForcedSubtitles(audioTracks: readonly AudioTrackChoice[]): boolean {
  // An older server leaves them out
  return audioTracks.some(({forced_text_track: forced}) => Boolean(forced));
}

/**
 * Returns the forced subtitles that show on the Screen, or null: when the User picked subtitles, and when
 * the audio has none.
 */
export function forcedSubtitlesOnScreen(playing: ScreenPlayback): TrackChoice | null {
  if (playing.text_track_id !== null) {
    return null;
  }
  const audioTrack = playing.audio_tracks.find(track => track.id === playing.audio_track_id);
  return audioTrack?.forced_text_track ?? null;
}

/** Returns whether the subtitles with this name are forced, which show while subtitles are off. */
export function isForcedSubtitles(audioTracks: readonly AudioTrackChoice[], name: string): boolean {
  return audioTracks.some(({forced_text_track: forced}) => forced?.name === name);
}

/**
 * Returns the name of the subtitles that have to show in place of those that do now, or null for none:
 * the ones the User picked, else the forced ones of the audio that plays. While the player can't name
 * its audio, they stay as they are.
 */
export function subtitlesToShow(
  audioTracks: readonly AudioTrackChoice[],
  /** The names of the tracks that play, or null without */
  {audio, subtitles}: {audio: string | null; subtitles: string | null},
): string | null {
  const audioTrack = audioTracks.find(track => track.name === audio);
  const isOff = subtitles === null || isForcedSubtitles(audioTracks, subtitles);
  if (!isOff || audioTrack === undefined) {
    return subtitles;
  }
  return audioTrack.forced_text_track?.name ?? null;
}
