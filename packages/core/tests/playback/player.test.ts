import type {Availability} from '@watchclub/api';
import {describe, expect, it} from 'vitest';
import {mediaToPlay} from '../../src/playback/player';

// biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
const IN_LIBRARY: Availability = {kind: 'in_library', media_id: 'media-1'};

describe('mediaToPlay', () => {
  it('is the Media the API names for a Movie in the Library', () => {
    expect(mediaToPlay(IN_LIBRARY, 'movie')).toBe('media-1');
  });

  it('is none for a Book, which Users read instead', () => {
    expect(mediaToPlay(IN_LIBRARY, 'book')).toBeNull();
  });

  it('is none for the Content Types the Player does not play yet', () => {
    expect(mediaToPlay(IN_LIBRARY, 'tv_show')).toBeNull();
    expect(mediaToPlay(IN_LIBRARY, 'sports_event')).toBeNull();
  });

  it('is none for a Content that is not in the Library', () => {
    expect(mediaToPlay({kind: 'requestable'}, 'movie')).toBeNull();
  });
});
