import type {PlayingTracks} from '@watchclub/api';
import {playingTracksByName, type StreamTracks} from '@watchclub/core/playback/player';
import type {AudioTrack, SubtitleTrack} from 'expo-video';

/** The Audio Tracks of a video, as its player knows them. */
interface AudioTracks {
  /** The one picked, or null when the player doesn't say */
  audioTrack: AudioTrack | null;
  availableAudioTracks: AudioTrack[];
}

/** The tracks of a video, as its player knows them. */
interface VideoTracks extends AudioTracks {
  /** The one that shows, or null without subtitles */
  subtitleTrack: SubtitleTrack | null;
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
export function playingTrackNames(video: VideoTracks): {
  audio: string | null;
  subtitles: string | null;
} {
  const audioTrack = playingAudioTrack(video);
  return {
    audio: audioTrack && trackLabel(audioTrack),
    subtitles: video.subtitleTrack && trackLabel(video.subtitleTrack),
  };
}

/**
 * Returns the tracks of the stream that play, or null until its present load has picked its
 * subtitles, as they would read as off. Both loads are given by their `reloadCount`.
 */
export function playingTracksOfLoad(
  stream: StreamTracks,
  video: VideoTracks,
  {reloadCount, pickedReload}: {reloadCount: number; pickedReload: number | null},
): PlayingTracks | null {
  return pickedReload === reloadCount
    ? playingTracksByName(stream, playingTrackNames(video))
    : null;
}

/** Returns the track's name in the stream, in the User's language, else the platform's name for it. */
export function trackLabel({label, name}: AudioTrack | SubtitleTrack): string {
  return name ?? label;
}
