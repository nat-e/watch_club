/**
 * Track Corrections: in the Media Browser, the Instance Administrator says what an Audio Track or a
 * Text Track really is, when its file marks it wrongly.
 */
import {mutationOptions} from '@tanstack/react-query';
import * as api from '@watchclub/api';
import {reloadMediaBrowser} from './media-files';

/** The details of a track that a correction can change. An Audio Track is never forced nor SDH. */
export interface CorrectableDetails {
  /** A BCP 47 tag, such as `fr-CA`, or null when it's unknown */
  language: string | null;
  isForced: boolean;
  isSdh: boolean;
}

/** A track that can be corrected. */
export interface CorrectableTrack {
  /** Its ID, which an import that reads its file again changes */
  id: api.TrackId;
  mediaFileId: api.MediaFileId;
  kind: 'audio' | 'text';
  /** Those WatchClub uses: the corrected ones, else the detected ones */
  details: CorrectableDetails;
  /** Those detected in its file */
  detected: CorrectableDetails;
}

/** Returns whether both say the same of a track. */
export function haveSameDetails(one: CorrectableDetails, other: CorrectableDetails): boolean {
  return (
    one.language === other.language && one.isForced === other.isForced && one.isSdh === other.isSdh
  );
}

/** A correction to save: the track, and what it really is. */
interface TrackCorrection {
  track: CorrectableTrack;
  details: CorrectableDetails;
}

/**
 * The mutation that corrects a track, then reloads the Media Browser's list. Saving the detected
 * details takes the correction away. It fails with `not_found` once an import read the file again.
 */
export const trackCorrectionMutation = mutationOptions({
  mutationFn: async ({track, details}: TrackCorrection, {client: queryClient}) => {
    // biome-ignore-start lint/style/useNamingConvention: the API's fields are snake_case
    const path = {id: track.mediaFileId, track_id: track.id};
    const {isForced, isSdh} = details;
    // Not the detected tag itself: the server would save it as a correction when it isn't canonical,
    // such as `tl`, which older imports saved for Tagalog
    const language = details.language === track.detected.language ? null : details.language;
    if (track.kind === 'audio') {
      await api.correctAudioTrack({path, body: {language}, throwOnError: true});
    } else {
      const body = {language, is_forced: isForced, is_sdh: isSdh};
      await api.correctTextTrack({path, body, throwOnError: true});
    }
    // biome-ignore-end lint/style/useNamingConvention: the API's fields are snake_case
    await reloadMediaBrowser(queryClient);
  },
  // Fails at once when the device is offline, so the form says so and keeps what was picked
  networkMode: 'always',
});
