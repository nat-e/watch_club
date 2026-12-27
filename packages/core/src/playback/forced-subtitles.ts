/**
 * The forced subtitles, which translate what the audio's language doesn't cover, such as signs. No menu
 * offers them: they show by themselves while subtitles are off, in the language of the audio. A player
 * keeps to that with `subtitlesToShow`, each time that its audio or its subtitles change.
 */
import type {AudioTrackChoice, TrackChoice} from '@watchclub/api';

/**
 * Returns the forced subtitles that go with these Audio Tracks, each once, in the order of the master
 * playlist, which lists them after the subtitles that the User can pick.
 */
export function forcedSubtitles(audioTracks: readonly AudioTrackChoice[]): TrackChoice[] {
  const forcedById = new Map<string, TrackChoice>();
  for (const {forced_text_track: forced} of audioTracks) {
    // An older server leaves it out
    if (forced) {
      forcedById.set(forced.id, forced);
    }
  }
  return [...forcedById.values()];
}

/** Returns whether the subtitles with this name are forced, which show while subtitles are off. */
export function isForcedSubtitles(audioTracks: readonly AudioTrackChoice[], name: string): boolean {
  return forcedSubtitles(audioTracks).some(track => track.name === name);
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
