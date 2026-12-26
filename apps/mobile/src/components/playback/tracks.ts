import type {AudioTrack, SubtitleTrack, VideoPlayer} from 'expo-video';

/** Returns the Audio Track that plays, or null while the video loads, and without sound. */
export function playingAudioTrack({
  audioTrack,
  availableAudioTracks,
}: Pick<VideoPlayer, 'audioTrack' | 'availableAudioTracks'>): AudioTrack | null {
  // Android says nothing of the Audio Track it started on: the stream's default
  return audioTrack ?? availableAudioTracks.find(track => track.isDefault) ?? null;
}

/** Returns the track's name in the stream, in the User's language, else the platform's name for it. */
export function trackLabel({label, name}: AudioTrack | SubtitleTrack): string {
  return name ?? label;
}
