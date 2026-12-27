/** Google's receiver framework, as the TV's code uses it: a test says what its player does. */
import type {Playback} from '@watchclub/api';
import type {PlayerManager} from 'chromecast-caf-receiver/cast.framework';
import {vi} from 'vitest';

/** The parts of the framework that the TV's code uses, with values of their own. */
export const FRAMEWORK = {
  // biome-ignore-start lint/style/useNamingConvention: the framework's names
  events: {
    DetailedErrorCode: {LOAD_INTERRUPTED: 904},
    EndedReason: {END_OF_STREAM: 'END_OF_STREAM'},
    ErrorSeverity: {CRITICAL: 2},
    EventType: {
      PLAY: 'PLAY',
      PAUSE: 'PAUSE',
      TIME_UPDATE: 'TIME_UPDATE',
      SEEKED: 'SEEKED',
      MEDIA_FINISHED: 'MEDIA_FINISHED',
      ERROR: 'ERROR',
    },
  },
  messages: {
    PlayerState: {PAUSED: 'PAUSED', PLAYING: 'PLAYING', BUFFERING: 'BUFFERING'},
    GenericMediaMetadata: class {},
    Image: class {
      constructor(readonly url: string) {}
    },
    LoadRequestData: class {},
    MediaInformation: class {},
  },
  // biome-ignore-end lint/style/useNamingConvention: the framework's names
};

/** A load that CAF was asked for. */
export interface Load {
  request: {
    currentTime: number;
    autoplay: boolean;
    media: {contentUrl: string; metadata: {title: string; subtitle?: string}};
  };
  /** Ends the load, with the video at this second */
  finish: (positionSeconds: number) => Promise<void>;
}

/** CAF's player, which does what a test says. Its tracks come in another order than their IDs. */
export class FakeManager {
  readonly loads: Load[] = [];
  // biome-ignore-start lint/style/useReadonlyClassProperties: the tests set them
  position = 0;
  state = 'IDLE';
  audioTrackId = 1;
  textTrackIds = [3];
  // biome-ignore-end lint/style/useReadonlyClassProperties: the tests set them
  readonly seek = vi.fn<(positionSeconds: number) => void>();
  readonly play = vi.fn<() => void>(() => {
    this.state = 'PLAYING';
  });
  readonly pause = vi.fn<() => void>(() => {
    this.state = 'PAUSED';
  });
  private readonly listeners = new Map<string, (event: object) => void>();

  /** Returns it as the framework's own. */
  asPlayerManager(): PlayerManager {
    // biome-ignore lint/nursery/noUnsafeTypeAssertion: it has all that the TV's code calls
    return this as unknown as PlayerManager;
  }

  /** Returns the last load it was asked for. */
  lastLoad(): Load {
    const load = this.loads[this.loads.length - 1];
    if (load === undefined) {
      throw new Error('the TV loaded nothing');
    }
    return load;
  }

  emit(type: string, event: object = {}) {
    this.listeners.get(type)?.(event);
  }

  addEventListener(type: string, listener: (event: object) => void) {
    this.listeners.set(type, listener);
  }

  removeEventListener(type: string) {
    this.listeners.delete(type);
  }

  load(request: Load['request']): Promise<void> {
    return new Promise(resolve => {
      this.loads.push({
        request,
        finish: async positionSeconds => {
          this.position = positionSeconds;
          this.state = request.autoplay ? 'PLAYING' : 'PAUSED';
          resolve();
          await vi.advanceTimersByTimeAsync(0);
        },
      });
    });
  }

  getCurrentTimeSec(): number {
    return this.position;
  }

  getPlayerState(): string {
    return this.state;
  }

  getAudioTracksManager() {
    return {
      getTracks: () => [{trackId: 2}, {trackId: 1}],
      getActiveId: () => this.audioTrackId,
      setActiveById: (id: number) => {
        this.audioTrackId = id;
      },
    };
  }

  getTextTracksManager() {
    return {
      getTracks: () => [{trackId: 4}, {trackId: 3}],
      getActiveIds: () => this.textTrackIds,
      setActiveByIds: (ids: number[]) => {
        this.textTrackIds = ids;
      },
    };
  }
}

// biome-ignore-start lint/style/useNamingConvention: the API's fields are snake_case
/** Returns an Episode as a Chromecast plays it, in French without subtitles. */
export function playbackOf(mediaFileId: string, changes: Partial<Playback> = {}): Playback {
  return {
    media_file_id: mediaFileId,
    stream_url: `/api/media-files/${mediaFileId}/stream/main.m3u8?token=t&for_chromecast=true`,
    content: {
      id: 'content',
      content_type: 'tv_show',
      external_id: '9000004',
      title: 'Corner Booth',
    },
    media: [{id: 'media', title: 'The Umbrella', group_number: 6, number_in_group: 15}],
    parts: [{number: 2, name: null}],
    image: null,
    start_seconds: 1800,
    markers: [],
    audio_tracks: [
      {id: 'audio-1', name: 'English', forced_text_track: null},
      {id: 'audio-2', name: 'French', forced_text_track: null},
    ],
    text_tracks: [
      {id: 'text-1', name: 'English'},
      {id: 'text-2', name: 'French'},
    ],
    starting_tracks: {audio_track_id: 'audio-2', text_track_id: null},
    qualities: [
      {name: '1080p', definition: '1080p', height: 1080},
      {name: '720p', definition: '720p', height: 720},
    ],
    locale: 'fr-FR',
    previous: null,
    next: null,
    ...changes,
  };
}
// biome-ignore-end lint/style/useNamingConvention: the API's fields are snake_case
