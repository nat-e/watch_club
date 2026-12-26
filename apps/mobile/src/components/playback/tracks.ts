import type {AudioTrack, SubtitleTrack, VideoPlayer} from 'expo-video';

/** The Audio Tracks of a video, as its player knows them. */
interface AudioTracks {
  /** The one picked, or null when the player doesn't say */
  audioTrack: AudioTrack | null;
  availableAudioTracks: AudioTrack[];
}

/** Returns the Audio Track that plays, or null while the video loads, and without sound. */
export function playingAudioTrack({
  audioTrack,
  availableAudioTracks,
}: AudioTracks): AudioTrack | null {
  // Android says nothing of the Audio Track it started on: the stream's default
  return audioTrack ?? availableAudioTracks.find(track => track.isDefault) ?? null;
}

/** Returns the names of the tracks that play, as `trackLabel` gives them, or null without. */
export function playingTrackNames(player: VideoPlayer): {
  audio: string | null;
  subtitles: string | null;
} {
  const audioTrack = playingAudioTrack(player);
  return {
    audio: audioTrack && trackLabel(audioTrack),
    subtitles: player.subtitleTrack && trackLabel(player.subtitleTrack),
  };
}

/** Returns the track's name in the stream, in the User's language, else the platform's name for it. */
export function trackLabel({label, name}: AudioTrack | SubtitleTrack): string {
  return name ?? label;
}
